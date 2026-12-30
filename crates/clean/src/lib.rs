//! Removes safe candidates for good, and moves others to the Trash when the user says so
//! (see `discard`), or deletes what Docker holds (see `erase`). For removal the order of steps is the safety contract:
//!
//! 1. look at the candidate again; only a fresh "safe" goes on,
//! 2. set the folder aside with one rename, so no program sees it half deleted,
//! 3. check once more that nothing uses it and nothing new appeared in it,
//! 4. move files that exist only there to the kept folder,
//! 5. delete.
//!
//! Until step 5 every problem puts everything back.

mod discard;
mod erase;
mod files;
mod journal;

use std::{
    fmt,
    fs::{self, File, TryLockError},
    io,
    path::{Path, PathBuf},
    time::Instant,
};

use freespace_rules::{
    ASKING_AGAIN, Candidate, Catalog, Kind, Location, Machine, Resource, Unsaved, data_dir,
    forget_worktree, prune_build_cache, recheck, unsaved, worktree_origin,
};
use freespace_verdict::{Usage, Verdict};

pub use discard::{Bin, can_discard};
pub use erase::can_erase;
use journal::Journal;
pub use journal::{Entry, Record, Stage};

/// Why nothing was removed.
#[derive(Debug)]
pub enum Refusal {
    /// It is gone or is no longer something to remove.
    Gone,
    NoLongerSafe(Verdict),
    /// A program opened it or wrote to it during the removal.
    UsedMeanwhile,
    /// The path is not a plain folder inside the home folder.
    UnexpectedPlace,
    Failed(io::Error),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone => write!(f, "gone or no longer removable"),
            Self::NoLongerSafe(verdict) => write!(f, "no longer safe: {verdict:?}"),
            Self::UsedMeanwhile => write!(f, "used during removal"),
            Self::UnexpectedPlace => write!(f, "not a plain folder inside home"),
            Self::Failed(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for Refusal {}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

#[derive(Debug)]
pub struct Removed {
    pub entry: Entry,
    /// Folder with the files saved from it.
    pub kept: Option<PathBuf>,
    /// Set when some files resisted. They are retried on the next [`Cleaner::open`].
    pub unfinished: Option<io::Error>,
}

/// An earlier removal that was interrupted, for example by a power cut.
#[derive(Debug)]
pub struct Recovered {
    pub entry: Entry,
    pub result: io::Result<Stage>,
}

/// Settles interrupted removals, if this home folder has any history.
///
/// # Errors
/// The same as for [`Cleaner::open`].
pub fn settle(home: &Path) -> io::Result<Vec<Recovered>> {
    if history(home)?.is_empty() {
        return Ok(vec![]);
    }
    Cleaner::open(home).map(|(_, recovered)| recovered)
}

/// Holds the only right to remove things in one home folder.
pub struct Cleaner {
    home: PathBuf,
    dir: PathBuf,
    journal: Journal,
    lock: File,
}

impl Cleaner {
    /// Takes the lock and settles removals that were interrupted earlier.
    ///
    /// # Errors
    /// `ResourceBusy` when another removal is running.
    pub fn open(home: &Path) -> io::Result<(Self, Vec<Recovered>)> {
        let home = dunce::canonicalize(home)?;
        let dir = data_dir(&home);
        files::private_dir(&dir)?;
        let lock = File::create(dir.join("lock"))?;
        lock.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => io::ErrorKind::ResourceBusy.into(),
            TryLockError::Error(e) => e,
        })?;
        let mut cleaner = Self {
            journal: Journal::open(&dir)?,
            home,
            dir,
            lock,
        };
        let recovered = cleaner.recover()?;
        Ok((cleaner, recovered))
    }

    /// Removes one candidate. `facts` must describe the computer at the time of the call;
    /// it is asked twice.
    ///
    /// # Errors
    /// After any error the candidate is where it was, unless putting it back failed too.
    /// That case is retried on the next [`Cleaner::open`].
    pub fn remove(
        &mut self,
        candidate: &Candidate,
        catalog: &Catalog,
        facts: &mut dyn FnMut() -> Machine,
    ) -> Result<Removed, Refusal> {
        let fresh = recheck(candidate, &facts(), catalog)?.ok_or(Refusal::Gone)?;
        let Verdict::Safe { save_first } = &fresh.verdict else {
            return Err(Refusal::NoLongerSafe(fresh.verdict));
        };
        let path = match &fresh.location {
            Location::Docker(resource) => return self.prune(&fresh, resource),
            Location::Path(path) => path,
        };
        if !self.is_plain_folder(path) || !save_first.iter().all(|p| files::is_inside(p)) {
            return Err(Refusal::UnexpectedPlace);
        }

        let mut entry = self.entry(&fresh)?;
        entry.saved.clone_from(save_first);
        if fresh.kind == Kind::Worktree {
            entry.worktree = Some(worktree_origin(path)?);
        }
        files::private_dir(&self.dir.join("removing"))?;
        self.journal.start(&entry)?;
        if let Err(refusal) = self.set_aside(&entry, path, facts) {
            self.put_back(&entry)?;
            return Err(refusal);
        }
        self.journal.stage(&entry.id, Stage::Deleting)?;
        let unfinished = self.finish(&entry).err();
        Ok(Removed {
            kept: (!entry.saved.is_empty()).then(|| self.kept(&entry)),
            entry,
            unfinished,
        })
    }

    fn set_aside(
        &self,
        entry: &Entry,
        path: &Path,
        facts: &mut dyn FnMut() -> Machine,
    ) -> Result<(), Refusal> {
        let aside = self.aside(entry);
        // On another disk this fails and nothing happens, which is what we want.
        files::move_folder(path, &aside).map_err(|e| {
            if files::is_held(&e) {
                Refusal::UsedMeanwhile
            } else {
                e.into()
            }
        })?;
        let now = facts();
        // A container started in the meantime may have opened something here before the
        // folder was moved out of its reach, and nothing would show it.
        if now.ask_usage(&aside, Instant::now() + ASKING_AGAIN) != Usage::Idle
            || now.is_in_container(path)
        {
            return Err(Refusal::UsedMeanwhile);
        }
        if entry.worktree.is_some() {
            let expected = Unsaved {
                changed: 0,
                save_first: entry.saved.clone(),
            };
            if unsaved(&aside)? != expected {
                return Err(Refusal::UsedMeanwhile);
            }
        }
        let kept = self.kept(entry);
        for file in &entry.saved {
            files::move_into(&aside, &kept, file)?;
        }
        Ok(())
    }

    /// Returns saved files to the folder and the folder to its place.
    fn put_back(&mut self, entry: &Entry) -> io::Result<()> {
        let (aside, kept) = (self.aside(entry), self.kept(entry));
        for file in &entry.saved {
            if files::exists(&kept.join(file)) {
                files::move_into(&kept, &aside, file)?;
            }
        }
        if files::exists(&aside) {
            let path = entry.path.as_deref().ok_or(io::ErrorKind::InvalidData)?;
            if files::exists(path) {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            files::move_folder(&aside, path)?;
        }
        if files::exists(&kept) {
            files::delete_empty(&kept)?;
        }
        self.journal.stage(&entry.id, Stage::PutBack)
    }

    /// Repeatable: a second call continues where the first one stopped.
    fn finish(&mut self, entry: &Entry) -> io::Result<()> {
        let aside = self.aside(entry);
        if files::exists(&aside) {
            files::delete(&aside)?;
        }
        if let (Some(origin), Some(path)) = (&entry.worktree, &entry.path) {
            // Space is already free. A leftover entry in git does no harm, and the
            // scan reports it, so this does not fail the removal.
            let _ = forget_worktree(&origin.common_dir, path);
        }
        self.journal.stage(&entry.id, Stage::Done)
    }

    fn prune(&mut self, candidate: &Candidate, resource: &Resource) -> Result<Removed, Refusal> {
        if *resource != Resource::BuildCache {
            return Err(Refusal::UnexpectedPlace);
        }
        let entry = self.entry(candidate)?;
        self.journal.start(&entry)?;
        let result = prune_build_cache();
        let stage = match result {
            Ok(()) => Stage::Done,
            Err(_) => Stage::Interrupted,
        };
        self.journal.stage(&entry.id, stage)?;
        result?;
        Ok(Removed {
            entry,
            kept: None,
            unfinished: None,
        })
    }

    fn recover(&mut self) -> io::Result<Vec<Recovered>> {
        let mut recovered = vec![];
        for Record { entry, stage } in journal::read(&self.dir)? {
            let result = match stage {
                Stage::Started if entry.path.is_none() => self
                    .journal
                    .stage(&entry.id, Stage::Interrupted)
                    .map(|()| Stage::Interrupted),
                // One rename decided it, so the thing is in one place or the other.
                Stage::Started if entry.to_trash => {
                    let still_there = entry.path.as_deref().is_some_and(files::exists);
                    let stage = if still_there {
                        Stage::PutBack
                    } else {
                        Stage::Trashed
                    };
                    self.journal.stage(&entry.id, stage).map(|()| stage)
                }
                Stage::Started => self.put_back(&entry).map(|()| Stage::PutBack),
                Stage::Deleting => self.finish(&entry).map(|()| Stage::Done),
                Stage::PutBack | Stage::Done | Stage::Trashed | Stage::Interrupted => continue,
            };
            recovered.push(Recovered { entry, result });
        }
        Ok(recovered)
    }

    fn entry(&self, candidate: &Candidate) -> io::Result<Entry> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(io::Error::other)?;
        Ok(Entry {
            id: now.as_nanos().to_string(),
            started: now.as_secs() as i64,
            name: candidate.name.clone(),
            path: candidate.path().map(Path::to_path_buf),
            allocated: candidate.allocated,
            exclusive: candidate.exclusive,
            restore: candidate.evidence.restore.clone(),
            worktree: None,
            saved: vec![],
            to_trash: false,
        })
    }

    fn is_plain_folder(&self, path: &Path) -> bool {
        path != self.home
            && path.starts_with(&self.home)
            && !self.dir.starts_with(path)
            && !path.starts_with(&self.dir)
            && fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
            // Equal only when no part of the path is a symbolic link.
            && dunce::canonicalize(path).is_ok_and(|real| real == path)
    }

    fn aside(&self, entry: &Entry) -> PathBuf {
        self.dir.join("removing").join(&entry.id)
    }

    fn kept(&self, entry: &Entry) -> PathBuf {
        kept_dir(&self.dir, entry)
    }
}

impl Drop for Cleaner {
    fn drop(&mut self) {
        // Closing the file is not enough: a helper started by another thread may hold
        // a copy of it for a moment. If this fails, the lock ends with that copy.
        let _ = self.lock.unlock();
    }
}

fn kept_dir(data: &Path, entry: &Entry) -> PathBuf {
    data.join("kept").join(&entry.id)
}

/// Where the files saved from `entry` are, if they are still there.
pub fn kept(home: &Path, entry: &Entry) -> Option<PathBuf> {
    let dir = kept_dir(&data_dir(home), entry);
    (!entry.saved.is_empty() && dir.is_dir()).then_some(dir)
}

/// Every removal in this home folder, oldest first.
///
/// # Errors
/// Fails when the history cannot be read or understood.
pub fn history(home: &Path) -> io::Result<Vec<Record>> {
    journal::read(&data_dir(home))
}
