use std::{
    collections::HashSet,
    fmt, fs, io,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use crate::{
    class::Class,
    disk::has_snapshots,
    list::{Buffer, Entry, Kind, Measure, list},
    tree::{Dir, DirId, LargeFile, Markers, Tree},
};

#[derive(Debug, Clone)]
pub struct ScanOptions {
    /// Absolute paths that must not be opened, such as other apps' private data.
    pub exclude: Vec<PathBuf>,
    /// Directory name suffixes that must not be opened, such as `.photoslibrary`.
    pub exclude_suffixes: Vec<String>,
    /// Mount points to enter although they look like other volumes.
    pub volumes: Vec<PathBuf>,
    /// Files at least this big are listed in [`Tree::large_files`].
    pub large_file: u64,
    /// Where to find out how much space is shared with other files. Twice as slow there.
    pub exclusive: Exclusive,
}

/// Folders in which [`Dir::exclusive`] is measured, always with everything below them.
#[derive(Clone, Default)]
pub enum Exclusive {
    #[default]
    Nowhere,
    Everywhere,
    /// Folders for whose path this is true, and linked git worktrees.
    In(Arc<dyn Fn(&Path) -> bool + Send + Sync>),
}

impl Exclusive {
    fn covers(&self, path: &Path) -> bool {
        match self {
            Self::Nowhere => false,
            Self::Everywhere => true,
            Self::In(is_wanted) => is_wanted(path),
        }
    }
}

impl fmt::Debug for Exclusive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nowhere => "Nowhere",
            Self::Everywhere => "Everywhere",
            Self::In(_) => "In(..)",
        })
    }
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            exclude: vec![],
            exclude_suffixes: vec![],
            volumes: vec![],
            large_file: 100_000_000,
            exclusive: Exclusive::Nowhere,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    Excluded,
    OtherVolume,
    CloudOnly,
    Unreadable(io::ErrorKind),
}

#[derive(Debug, Clone)]
pub struct Skipped {
    pub path: PathBuf,
    pub reason: SkipReason,
}

/// Running totals, readable from another thread during a scan.
#[derive(Debug, Default)]
pub struct Progress {
    files: AtomicU64,
    bytes: AtomicU64,
}

impl Progress {
    pub fn files(&self) -> u64 {
        self.files.load(Ordering::Relaxed)
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }
}

struct Job {
    id: DirId,
    path: PathBuf,
    /// Measure how much space is shared with other files.
    exclusive: bool,
}

struct State {
    todo: Vec<Job>,
    dirs: Vec<Dir>,
    large_files: Vec<LargeFile>,
    skipped: Vec<Skipped>,
    seen_inodes: HashSet<(u64, u64)>,
    busy: usize,
}

struct Shared<'a> {
    state: Mutex<State>,
    changed: Condvar,
    options: &'a ScanOptions,
    progress: &'a Progress,
    /// Volumes that are read. Other ones are skipped.
    devices: Vec<Option<u64>>,
    /// What to do in folders covered by [`ScanOptions::exclusive`].
    measure: Measure,
}

impl Shared<'_> {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Walks everything below `root`.
///
/// # Errors
/// Fails when `root` itself cannot be read. Problems further down are listed in
/// [`Tree::skipped`] and mark the affected directories as incomplete.
pub fn scan(root: &Path, options: &ScanOptions) -> io::Result<Tree> {
    scan_with(root, options, &Progress::default())
}

/// Like [`scan`], and keeps `progress` up to date.
///
/// # Errors
/// The same as for [`scan`].
pub fn scan_with(root: &Path, options: &ScanOptions, progress: &Progress) -> io::Result<Tree> {
    let root = dunce::canonicalize(root)?;
    fs::read_dir(&root)?;
    let mut devices = vec![device_of(&root)?];
    // One that is gone is not entered either.
    devices.extend(options.volumes.iter().filter_map(|v| device_of(v).ok()));
    let shared = Shared {
        state: Mutex::new(State {
            todo: vec![Job {
                id: DirId(0),
                path: root.clone(),
                exclusive: options.exclusive.covers(&root),
            }],
            dirs: vec![empty_dir(root.clone().into_os_string(), None)],
            large_files: vec![],
            skipped: vec![],
            seen_inodes: HashSet::new(),
            busy: 0,
        }),
        changed: Condvar::new(),
        options,
        progress,
        devices,
        measure: if has_snapshots(&root) {
            Measure::Exactly
        } else {
            Measure::ByFlags
        },
    };
    let workers = thread::available_parallelism().map_or(4, NonZeroUsize::get);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| work(&shared));
        }
    });
    let state = shared
        .state
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    Ok(Tree::new(
        root,
        state.dirs,
        state.large_files,
        state.skipped,
    ))
}

fn work(shared: &Shared<'_>) {
    let mut buffer = Buffer::default();
    let mut entries = vec![];
    while let Some(mut job) = next(shared) {
        let mut result = list(
            &job.path,
            if job.exclusive {
                shared.measure
            } else {
                Measure::No
            },
            &mut buffer,
            &mut entries,
        );
        // Whether a folder is a worktree shows only after reading it.
        if !job.exclusive
            && matches!(shared.options.exclusive, Exclusive::In(_))
            && entries
                .iter()
                .any(|e| Markers::of(&e.name, e.kind != Kind::Other) == Markers::GIT_FILE)
        {
            job.exclusive = true;
            result = list(&job.path, shared.measure, &mut buffer, &mut entries);
        }
        let found = sort_out(shared, job.id, &job.path, &mut entries);
        record(shared, job, result.err(), found);
    }
}

fn next(shared: &Shared<'_>) -> Option<Job> {
    let mut state = shared.lock();
    loop {
        if let Some(job) = state.todo.pop() {
            state.busy += 1;
            return Some(job);
        }
        if state.busy == 0 {
            return None;
        }
        state = shared
            .changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

#[derive(Default)]
struct Found {
    markers: Markers,
    allocated: u64,
    exclusive: u64,
    files: u64,
    secrets: u32,
    modified: Option<i64>,
    classes: [u64; Class::COUNT],
    /// Hard-linked files, counted under the lock so that each is counted once.
    linked: Vec<((u64, u64), u64)>,
    dirs: Vec<(Entry, PathBuf)>,
    large_files: Vec<LargeFile>,
    skipped: Vec<Skipped>,
}

fn sort_out(shared: &Shared<'_>, id: DirId, path: &Path, entries: &mut Vec<Entry>) -> Found {
    let mut found = Found::default();
    for entry in entries.drain(..) {
        let is_dir = entry.kind != Kind::Other;
        let marker = Markers::of(&entry.name, is_dir);
        found.markers.add(marker);
        if is_dir {
            let child = path.join(&entry.name);
            match skip_reason(shared, &child, &entry) {
                Some(reason) => found.skipped.push(Skipped {
                    path: child,
                    reason,
                }),
                None => found.dirs.push((entry, child)),
            }
            continue;
        }
        found.files += 1;
        found.secrets += u32::from(marker == Markers::SECRET);
        found.exclusive += entry.exclusive;
        if let Some(class) = Class::of(&entry.name) {
            found.classes[class as usize] += entry.allocated;
        }
        match entry.shared_inode {
            Some(inode) => found.linked.push((inode, entry.allocated)),
            None => found.allocated += entry.allocated,
        }
        // Finder rewrites .DS_Store when a folder is merely viewed.
        if entry.name != ".DS_Store" {
            found.modified = found.modified.max(Some(entry.modified));
        }
        if entry.allocated >= shared.options.large_file {
            found.large_files.push(LargeFile {
                dir: id,
                name: entry.name,
                allocated: entry.allocated,
                modified: entry.modified,
            });
        }
    }
    found
}

fn skip_reason(shared: &Shared<'_>, path: &Path, entry: &Entry) -> Option<SkipReason> {
    let name = entry.name.to_string_lossy();
    if shared.options.exclude.iter().any(|e| e == path)
        || shared
            .options
            .exclude_suffixes
            .iter()
            .any(|s| name.ends_with(s.as_str()))
    {
        Some(SkipReason::Excluded)
    } else if entry.kind == Kind::CloudDir {
        Some(SkipReason::CloudOnly)
    } else if !shared.devices.contains(&entry.device) {
        Some(SkipReason::OtherVolume)
    } else {
        None
    }
}

fn record(shared: &Shared<'_>, job: Job, error: Option<io::Error>, mut found: Found) {
    let id = job.id;
    let mut guard = shared.lock();
    let state = &mut *guard;
    for (inode, bytes) in found.linked {
        if state.seen_inodes.insert(inode) {
            found.allocated += bytes;
        }
    }
    shared
        .progress
        .files
        .fetch_add(found.files, Ordering::Relaxed);
    shared
        .progress
        .bytes
        .fetch_add(found.allocated, Ordering::Relaxed);
    if let Some(error) = &error {
        found.skipped.push(Skipped {
            path: job.path,
            reason: SkipReason::Unreadable(error.kind()),
        });
    }
    let dir = &mut state.dirs[id.index()];
    dir.markers = found.markers;
    dir.allocated = found.allocated;
    dir.exclusive = job.exclusive.then_some(found.exclusive);
    dir.files = found.files;
    dir.secrets = found.secrets;
    dir.modified = found.modified;
    dir.classes = found.classes;
    dir.incomplete = !found.skipped.is_empty();
    state.skipped.append(&mut found.skipped);
    state.large_files.append(&mut found.large_files);
    for (entry, path) in found.dirs {
        let child = DirId(state.dirs.len() as u32);
        let exclusive = job.exclusive || shared.options.exclusive.covers(&path);
        state.dirs.push(empty_dir(entry.name, Some(id)));
        state.todo.push(Job {
            id: child,
            path,
            exclusive,
        });
    }
    state.busy -= 1;
    drop(guard);
    shared.changed.notify_all();
}

fn empty_dir(name: std::ffi::OsString, parent: Option<DirId>) -> Dir {
    Dir {
        name,
        parent,
        markers: Markers::default(),
        allocated: 0,
        exclusive: None,
        files: 0,
        modified: None,
        secrets: 0,
        incomplete: false,
        classes: [0; Class::COUNT],
    }
}

#[cfg(unix)]
fn device_of(path: &Path) -> io::Result<Option<u64>> {
    use std::os::unix::fs::MetadataExt;
    // Entry listings report the 32-bit `dev_t`, so compare in the same width.
    fs::metadata(path).map(|m| {
        Some(if cfg!(target_os = "macos") {
            m.dev() & 0xFFFF_FFFF
        } else {
            m.dev()
        })
    })
}

#[cfg(not(unix))]
fn device_of(_path: &Path) -> io::Result<Option<u64>> {
    Ok(None)
}
