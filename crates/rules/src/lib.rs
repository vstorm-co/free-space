//! Finds removal candidates in a scanned tree and gathers evidence about each.
//! Read-only: nothing here changes the disk.

mod browser;
mod catalog;
mod deps;
mod disk;
mod docker;
mod environments;
mod git;
#[cfg(windows)]
mod holders;
mod known;
mod machine;
mod names;
mod orphans;
mod outside;
mod personal;
mod places;
#[cfg(target_os = "linux")]
mod proc;
mod process;
mod programs;
mod projects;
mod recheck;
mod rest;
mod scratch;
mod time;
mod worktrees;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use freespace_scan::{DirId, Exclusive, ScanOptions, Tree, knows_shared_space, scan};
use freespace_verdict::{Doubt, Evidence, Usage, Verdict, judge};
use serde::Serialize;

pub use catalog::{Catalog, CatalogError, Topic};
pub use disk::Disk;
pub use docker::{DockerStatus, Resource, prune_build_cache, remove};
pub use git::{WorktreeOrigin, forget_worktree, worktree_origin};
pub use machine::{App, Machine, OpenPath};
pub use names::polish;
pub use recheck::recheck;
pub use scratch::Scratch;
pub use worktrees::{Unsaved, unsaved};

/// How long a scan may ask Windows who uses the folders it found.
const ASKING: Duration = Duration::from_secs(60);
/// The same for one folder that is about to be removed.
pub const ASKING_AGAIN: Duration = Duration::from_secs(300);
/// Anything smaller is noise, including what is left after inner candidates are taken out.
const SMALLEST: u64 = 1_000_000;
/// Days after which a project counts as abandoned.
const LONG_UNUSED: u32 = 90;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Worktree,
    Known,
    ProjectDependencies,
    Docker,
    Personal,
    Orphan,
    Project,
    Program,
    /// Data of an installed program.
    AppData,
    /// The system and remains that belong to nothing else.
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Location {
    Path(PathBuf),
    Docker(docker::Resource),
}

#[derive(Debug, Clone, Serialize)]
pub struct Candidate {
    pub kind: Kind,
    pub name: String,
    pub location: Location,
    /// Set when the kind alone does not tell what it holds.
    pub topic: Option<Topic>,
    /// The project that a worktree was made from.
    pub worktree_of: Option<String>,
    /// Space it takes, without files that have to be saved first.
    pub allocated: u64,
    /// The part certain to come back; the rest may be shared with other files.
    /// Measured only for safe candidates, because it is slow.
    pub exclusive: Option<u64>,
    /// Newest write inside, in seconds since the Unix epoch.
    pub modified: Option<i64>,
    pub evidence: Evidence,
    #[serde(flatten)]
    pub verdict: Verdict,
}

impl Candidate {
    fn new(kind: Kind, name: String, location: Location, evidence: Evidence) -> Self {
        let verdict = judge(&evidence);
        Self {
            kind,
            name,
            location,
            topic: None,
            worktree_of: None,
            allocated: 0,
            exclusive: None,
            modified: None,
            evidence,
            verdict,
        }
    }

    fn in_tree(kind: Kind, name: String, tree: &Tree, id: DirId, mut evidence: Evidence) -> Self {
        let dir = tree.dir(id);
        if dir.incomplete {
            evidence.doubts.push(Doubt::NotFullyRead);
        }
        Self {
            allocated: dir.allocated,
            modified: dir.modified,
            ..Self::new(kind, name, Location::Path(tree.path(id)), evidence)
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.location {
            Location::Path(path) => Some(path),
            Location::Docker(_) => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct DeadWorktrees {
    pub repository: PathBuf,
    pub missing: Vec<PathBuf>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub candidates: Vec<Candidate>,
    /// Git still lists these worktrees although their folders are gone.
    pub dead_worktrees: Vec<DeadWorktrees>,
    pub docker: DockerStatus,
}

/// Where this program keeps its history and saved files.
pub fn data_dir(home: &Path) -> PathBuf {
    home.join(if cfg!(target_os = "macos") {
        "Library/Application Support/Free Space"
    } else if cfg!(windows) {
        "AppData/Local/Free Space"
    } else {
        ".local/share/free-space"
    })
}

/// The whole disk, or only the home folder when [`Machine::disk`] is not set.
pub fn scan_root<'a>(machine: &'a Machine, catalog: &Catalog) -> (&'a Path, ScanOptions) {
    let mut options = if machine.full_access {
        // Cloud folders may start downloads even when they may be opened.
        ScanOptions {
            exclude: vec![
                data_dir(&machine.home),
                machine.home.join("Library/CloudStorage"),
            ],
            ..ScanOptions::default()
        }
    } else {
        scan_options(&machine.home)
    };
    // Measured on the way, because reading these folders again would take half as long
    // as the whole scan.
    if knows_shared_space(&machine.home) {
        let known = catalog.may_be_safe(&machine.home);
        let home = machine.home.clone();
        options.exclusive = Exclusive::In(Arc::new(move |path| {
            known.contains(path) || deps::may_be_dependencies(path, &home)
        }));
    }
    let Some(disk) = &machine.disk else {
        return (&machine.home, options);
    };
    options.exclude.extend(disk.exclude.iter().cloned());
    options.volumes.clone_from(&disk.volumes);
    (&disk.root, options)
}

/// Leaves out private data of other apps and cloud folders. Opening them would show
/// macOS permission prompts or start downloads.
pub fn scan_options(home: &Path) -> ScanOptions {
    ScanOptions {
        exclude: [
            "Containers",
            "Group Containers",
            "Mobile Documents",
            "CloudStorage",
        ]
        .map(|name| home.join("Library").join(name))
        .into_iter()
        .chain([data_dir(home)])
        .collect(),
        exclude_suffixes: [".photoslibrary", ".musiclibrary", ".tvlibrary"]
            .map(Into::into)
            .to_vec(),
        ..ScanOptions::default()
    }
}

/// What [`analyse_with`] is about to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Asks git, Docker and the list of running programs about each candidate.
    Checking,
    /// Finds out how much space is certain to come back.
    Measuring,
}

pub fn analyse(tree: &Tree, machine: &Machine, catalog: &Catalog) -> Report {
    analyse_with(tree, machine, catalog, &mut |_| {})
}

/// Earlier detectors know more about a folder, so they win over later ones.
pub fn analyse_with(
    tree: &Tree,
    machine: &Machine,
    catalog: &Catalog,
    announce: &mut dyn FnMut(Phase),
) -> Report {
    announce(Phase::Checking);
    let (docker, all_found) = thread::scope(|scope| {
        // Docker may take seconds to answer.
        let docker = scope.spawn(|| docker::find(machine));
        // What is inside a worktree matters only when the whole of it cannot go.
        let (whole, others) = worktrees::find(tree, machine)
            .into_iter()
            .partition(|c| matches!(c.verdict, Verdict::Safe { .. }));
        let found = [
            whole,
            known::find(tree, machine, catalog),
            browser::find(tree, machine),
            deps::find(tree, machine),
            outside::find(tree, machine),
            others,
            projects::find(tree, machine),
            personal::find(tree, machine),
            orphans::find(tree, machine, catalog),
            programs::find(tree, machine),
            rest::caches(tree, machine),
            scratch::find(tree, machine),
            rest::app_data(tree, machine),
            rest::places(tree, machine),
        ];
        let docker = docker
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        (docker, found)
    });
    let mut candidates = vec![];
    for found in all_found {
        add_without_overlap(&mut candidates, found);
    }
    let deadline = Instant::now() + ASKING;
    // The biggest first, in case the time runs out.
    candidates.sort_by_key(|c| std::cmp::Reverse(c.allocated));
    // Caches of one program share its profile.
    let mut answers: HashMap<PathBuf, Usage> = HashMap::new();
    for candidate in &mut candidates {
        ask_usage(candidate, machine, &mut |path| {
            let ask = || machine.ask_usage(path, deadline);
            answers.entry(path.into()).or_insert_with(ask).clone()
        });
    }
    announce(Phase::Measuring);
    for candidate in &mut candidates {
        measure_exclusive(candidate, Some(tree));
    }
    if let Some(store) = &docker.store {
        take_out(&mut candidates, tree, store, &docker.candidates);
    }
    candidates.extend(docker.candidates);
    if let Some(disk) = &machine.disk {
        candidates.push(rest::unexplained(&candidates, disk, machine.full_access));
    }
    candidates.sort_by_key(|c| std::cmp::Reverse(c.allocated));
    Report {
        candidates,
        dead_worktrees: worktrees::dead(tree),
        docker: docker.status,
    }
}

/// Asks the system who uses the folder, when only this answer is missing to call it safe.
fn ask_usage(candidate: &mut Candidate, machine: &Machine, ask: &mut dyn FnMut(&Path) -> Usage) {
    if !machine.ask_about_files || candidate.evidence.usage != Usage::NotChecked {
        return;
    }
    let Some(path) = candidate.path() else { return };
    let mut evidence = candidate.evidence.clone();
    evidence.usage = Usage::Idle;
    if !matches!(judge(&evidence), Verdict::Safe { .. }) {
        return;
    }
    let profile = browser::profile_of(path, &machine.home);
    evidence.usage = ask(profile.as_deref().unwrap_or(path));
    candidate.verdict = judge(&evidence);
    candidate.evidence = evidence;
}

/// Docker's own folder was already counted, as far as it could be read.
fn take_out(candidates: &mut [Candidate], tree: &Tree, store: &Path, inside: &[Candidate]) {
    let Some(counted) = tree.find(store).map(|id| tree.dir(id).allocated) else {
        return;
    };
    let holder = candidates
        .iter_mut()
        .filter(|c| c.path().is_some_and(|p| store.starts_with(p)))
        .max_by_key(|c| c.path().map(|p| p.components().count()));
    if let Some(holder) = holder {
        let bytes: u64 = inside.iter().map(|c| c.allocated).sum();
        holder.allocated = holder.allocated.saturating_sub(bytes.min(counted));
    }
}

/// Takes the answer from `tree` when that scan measured the folder.
fn measure_exclusive(candidate: &mut Candidate, tree: Option<&Tree>) {
    let Some(path) = candidate.path() else { return };
    if !matches!(candidate.verdict, Verdict::Safe { .. }) || !knows_shared_space(path) {
        return;
    }
    let known = tree.and_then(|tree| tree.dir(tree.find(path)?).exclusive);
    let measured = known.or_else(|| {
        // The folder may disappear after the first scan. The size then stays unmeasured.
        let options = ScanOptions {
            exclusive: Exclusive::Everywhere,
            ..ScanOptions::default()
        };
        scan(path, &options).ok()?.total().exclusive
    });
    candidate.exclusive = measured.map(|bytes| bytes.min(candidate.allocated));
}

/// Drops candidates inside accepted ones and stops outer ones from counting inner ones twice.
fn add_without_overlap(accepted: &mut Vec<Candidate>, found: Vec<Candidate>) {
    for mut candidate in found {
        let Some(path) = candidate.path().map(Path::to_path_buf) else {
            continue;
        };
        let mut inside = false;
        for other in accepted.iter() {
            let Some(other_path) = other.path() else {
                continue;
            };
            if path.starts_with(other_path) {
                inside = true;
            } else if other_path.starts_with(&path) {
                candidate.allocated = candidate.allocated.saturating_sub(other.allocated);
            }
        }
        if !inside && candidate.allocated >= SMALLEST {
            accepted.push(candidate);
        }
    }
}

/// Inside or equal to a rebuildable folder of `root`.
fn is_in_rebuildable(root: &Path, relative: &Path) -> bool {
    relative
        .ancestors()
        .filter(|a| !a.as_os_str().is_empty())
        .any(|a| is_rebuildable(&root.join(a)))
}

/// Folders that tools recreate from files kept elsewhere.
fn is_rebuildable(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    matches!(
        name,
        "node_modules" | ".venv" | "venv" | "__pycache__" | ".next" | ".nuxt" | ".svelte-kit" | ".turbo"
            | ".parcel-cache" | ".pytest_cache" | ".mypy_cache" | ".ruff_cache" | ".tox" | ".DS_Store"
            | "next-env.d.ts"
    ) || [".pyc", ".tsbuildinfo", ".egg-info"].iter().any(|s| name.ends_with(s))
        // Cargo and others mark disposable folders with this file.
        || path.join("CACHEDIR.TAG").is_file()
}
