//! Moves things to the Trash that nobody can prove safe, because the user said so.
//! The way back is the Trash itself, so nothing here deletes.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Instant, UNIX_EPOCH},
};

use freespace_rules::{ASKING_AGAIN, Candidate, Catalog, Kind, Machine, Topic, recheck};
use freespace_scan::{ScanOptions, scan};
use freespace_verdict::{Doubt, Hold, Usage, Verdict};

use crate::{Cleaner, Refusal, Removed, Stage};

/// Moves one path to the Trash of the system.
pub type Bin<'a> = &'a mut dyn FnMut(&Path) -> io::Result<()>;

/// Whether the user may choose to move it to the Trash.
///
/// Left out: what must stay, what lives inside Docker, and stores that only their own
/// program can tidy up, such as the photo library.
pub fn can_discard(candidate: &Candidate) -> bool {
    let kind = match candidate.kind {
        Kind::Personal
        | Kind::Orphan
        | Kind::Project
        | Kind::ProjectDependencies
        | Kind::Program
        | Kind::Worktree => true,
        Kind::Known => !matches!(
            candidate.topic,
            Some(Topic::Trash | Topic::Mail | Topic::Photos | Topic::Containers)
        ),
        Kind::Docker | Kind::AppData | Kind::System => false,
    };
    kind && candidate.path().is_some() && matches!(candidate.verdict, Verdict::Decide { .. })
}

impl Cleaner {
    /// Moves one candidate to the Trash. `since` is when the user's scan began, in seconds
    /// since the Unix epoch: anything written later was not part of the decision.
    ///
    /// # Errors
    /// After any error the candidate is where it was, unless the system lost it on the way.
    pub fn discard(
        &mut self,
        candidate: &Candidate,
        since: i64,
        machine: &Machine,
        catalog: &Catalog,
        bin: Bin<'_>,
    ) -> Result<Removed, Refusal> {
        let path = candidate
            .path()
            .filter(|_| can_discard(candidate))
            .ok_or(Refusal::UnexpectedPlace)?;
        if !self.may_discard(candidate.kind, path, machine) {
            return Err(Refusal::UnexpectedPlace);
        }
        match machine.ask_usage(path, Instant::now() + ASKING_AGAIN) {
            Usage::Idle => {}
            Usage::InUse { by } => {
                let holds = vec![Hold::InUse { by }];
                return Err(Refusal::NoLongerSafe(Verdict::Keep { holds }));
            }
            Usage::NotChecked => {
                let doubts = vec![Doubt::UsageNotChecked];
                return Err(Refusal::NoLongerSafe(Verdict::Decide { doubts }));
            }
        }
        if newest_write(path)? > since {
            return Err(Refusal::Gone);
        }
        // Git and lock files may say something new. Other kinds have nothing more to ask.
        if matches!(
            candidate.kind,
            Kind::Worktree | Kind::Known | Kind::ProjectDependencies
        ) {
            let fresh = recheck(candidate, machine, catalog)?.ok_or(Refusal::Gone)?;
            if matches!(fresh.verdict, Verdict::Keep { .. }) {
                return Err(Refusal::NoLongerSafe(fresh.verdict));
            }
        }

        let mut entry = self.entry(candidate)?;
        entry.to_trash = true;
        self.journal.start(&entry)?;
        if let Err(error) = bin(path) {
            let stage = if fs::symlink_metadata(path).is_ok() {
                Stage::PutBack
            } else {
                Stage::Interrupted
            };
            self.journal.stage(&entry.id, stage)?;
            return Err(error.into());
        }
        self.journal.stage(&entry.id, Stage::Trashed)?;
        Ok(Removed {
            entry,
            kept: None,
            unfinished: None,
        })
    }

    fn may_discard(&self, kind: Kind, path: &Path, machine: &Machine) -> bool {
        let in_place = match kind {
            // Outside the home folder only programs, caches and temporary files are offered.
            Kind::Program => path.extension().is_some_and(|e| e == "app"),
            _ => path.starts_with(&self.home) || machine.scratch.holds(path),
        };
        in_place
            && !self.home.starts_with(path)
            && !self.dir.starts_with(path)
            && !path.starts_with(&self.dir)
            // Equal only when no part of the path is a symbolic link.
            && dunce::canonicalize(path).is_ok_and(|real: PathBuf| real == path)
    }
}

fn newest_write(path: &Path) -> Result<i64, Refusal> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Refusal::Gone),
        Err(e) => return Err(e.into()),
    };
    if meta.is_dir() {
        let tree = scan(path, &ScanOptions::default())?;
        return Ok(tree.total().modified.unwrap_or(0));
    }
    let age = meta.modified()?.duration_since(UNIX_EPOCH);
    Ok(age.map_or(0, |d| d.as_secs() as i64))
}
