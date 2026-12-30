//! What macOS keeps outside the home folder for a while: memory that did not fit in RAM,
//! caches of programs and temporary files.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use freespace_scan::{DirId, ScanOptions, Tree, scan};
use freespace_verdict::{Doubt, Evidence, Hold, Restore, Usage};

use crate::{Candidate, Kind, Location, Machine, Topic, rest};

const SMALLEST: u64 = 50_000_000;
/// A temporary file untouched for this long is probably forgotten.
const FORGOTTEN: u32 = 3;

/// Where the system keeps such things for this user. Empty when they are not looked at.
#[derive(Debug, Clone, Default)]
pub struct Scratch {
    /// Holds one folder per program.
    pub caches: Option<PathBuf>,
    pub temporary: Vec<PathBuf>,
    /// Memory of programs, moved to the disk when RAM runs short.
    pub swap: Option<PathBuf>,
    /// A copy of the memory for the time of sleep.
    pub sleep: Option<PathBuf>,
}

impl Scratch {
    pub(crate) fn current() -> Self {
        if !cfg!(target_os = "macos") {
            return Self::default();
        }
        let folder = |name: &str| {
            let mut command = crate::process::command("/usr/bin/getconf");
            let (done, out) =
                crate::process::output(command.arg(name), Duration::from_secs(5)).ok()?;
            let path = String::from_utf8(out).ok()?;
            // The answer goes through the link `/var`.
            done.then(|| dunce::canonicalize(path.trim()).ok())
                .flatten()
        };
        Self {
            caches: folder("DARWIN_USER_CACHE_DIR"),
            temporary: folder("DARWIN_USER_TEMP_DIR")
                .into_iter()
                .chain([PathBuf::from("/private/tmp")])
                .collect(),
            swap: Some("/System/Volumes/VM".into()),
            sleep: Some("/private/var/vm".into()),
        }
    }

    /// Whether `path` is one thing directly in a cache or temporary folder.
    pub fn holds(&self, path: &Path) -> bool {
        let parent = path.parent();
        self.caches
            .iter()
            .chain(&self.temporary)
            .any(|folder| parent == Some(folder))
    }
}

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let scratch = &machine.scratch;
    let caches = scratch
        .caches
        .iter()
        .flat_map(|folder| rest::caches_in(tree, machine, folder))
        // Parts of the system stay together with its other files.
        .filter(|c| !c.evidence.holds.contains(&Hold::PartOfSystem));
    let temporary = scratch
        .temporary
        .iter()
        .flat_map(|folder| temporary(tree, machine, folder));
    memory(tree, scratch)
        .into_iter()
        .chain(caches)
        .chain(temporary)
        .collect()
}

/// Never offered: the system uses these files and would stop without them.
fn memory(tree: &Tree, scratch: &Scratch) -> Vec<Candidate> {
    let entry = |path: &Path, name: &str, allocated, hold| {
        let mut evidence = Evidence::new(Restore::NotKnown, Usage::NotChecked);
        evidence.holds.push(hold);
        Candidate {
            allocated,
            topic: Some(Topic::Memory),
            ..Candidate::new(
                Kind::System,
                name.into(),
                Location::Path(path.into()),
                evidence,
            )
        }
    };
    let swap = scratch.swap.iter().filter_map(|path| {
        // On a volume of its own, which the main scan leaves out.
        let size = scan(path, &ScanOptions::default()).ok()?.total().allocated;
        let name = "Memory moved to the disk";
        Some(entry(path, name, size, Hold::UntilRestart))
    });
    let sleep = scratch.sleep.iter().filter_map(|path| {
        let size = tree.dir(tree.find(path)?).allocated;
        let name = "Memory saved for sleep";
        Some(entry(path, name, size, Hold::PartOfSystem))
    });
    swap.chain(sleep).collect()
}

fn temporary(tree: &Tree, machine: &Machine, folder: &Path) -> Vec<Candidate> {
    let Some(id) = tree.find(folder) else {
        return vec![];
    };
    let folders = tree
        .children(id)
        .iter()
        .map(|child| Found::folder(tree, *child));
    let files = tree
        .large_files
        .iter()
        .filter(|file| file.dir == id)
        .map(|file| Found {
            path: folder.join(&file.name),
            allocated: file.allocated,
            modified: Some(file.modified),
            incomplete: false,
        });
    folders
        .chain(files)
        .filter(|found| found.allocated >= SMALLEST && is_own(&found.path, &machine.home))
        .map(|found| {
            let mut evidence = Evidence::new(Restore::NotKnown, machine.usage(&found.path));
            if found.incomplete {
                evidence.doubts.push(Doubt::NotFullyRead);
            }
            let days = found.modified.map(|time| machine.days_since(time));
            if let Some(days) = days.filter(|days| *days < FORGOTTEN) {
                evidence.holds.push(Hold::UsedLately { days });
            }
            let name = found.path.file_name().unwrap_or_default();
            Candidate {
                allocated: found.allocated,
                modified: found.modified,
                topic: Some(Topic::Temporary),
                ..Candidate::new(
                    Kind::Personal,
                    name.to_string_lossy().into_owned(),
                    Location::Path(found.path),
                    evidence,
                )
            }
        })
        .collect()
}

struct Found {
    path: PathBuf,
    allocated: u64,
    modified: Option<i64>,
    incomplete: bool,
}

impl Found {
    fn folder(tree: &Tree, id: DirId) -> Self {
        let dir = tree.dir(id);
        Self {
            path: tree.path(id),
            allocated: dir.allocated,
            modified: dir.modified,
            incomplete: dir.incomplete,
        }
    }
}

/// Every account writes to the same temporary folder.
#[cfg(unix)]
fn is_own(path: &Path, home: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let owner = |path: &Path| fs::symlink_metadata(path).map(|meta| meta.uid()).ok();
    owner(home).is_some_and(|own| owner(path) == Some(own))
}

#[cfg(not(unix))]
fn is_own(path: &Path, _home: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}
