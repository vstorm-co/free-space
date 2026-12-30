//! Installed dependencies of projects nobody has touched for a while.

use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use freespace_scan::{Dir, DirId, Markers, Tree};
use freespace_verdict::{Doubt, Evidence, Hold, Restore};

use crate::{Candidate, Kind, Machine, git, is_rebuildable};

const STALE_DAYS: u32 = 21;
const SMALLEST: u64 = 50_000_000;

const NODE: &[(&str, &str)] = &[
    ("package-lock.json", "npm ci"),
    ("pnpm-lock.yaml", "pnpm install --frozen-lockfile"),
    ("yarn.lock", "yarn install --immutable"),
    ("bun.lock", "bun install --frozen-lockfile"),
    ("bun.lockb", "bun install --frozen-lockfile"),
];
const PYTHON: &[(&str, &str)] = &[
    ("uv.lock", "uv sync --frozen"),
    ("poetry.lock", "poetry install"),
    ("Pipfile.lock", "pipenv sync"),
];
const RUST: &[(&str, &str)] = &[("Cargo.toml", "cargo build")];

/// A quick look at the path alone.
pub(crate) fn may_be_dependencies(path: &Path, home: &Path) -> bool {
    let name = path.file_name().unwrap_or_default();
    ["node_modules", ".venv", "venv", "target"]
        .iter()
        .any(|n| *n == name)
        && path.parent().is_some_and(|p| in_visible_project(p, home))
}

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    tree.iter()
        .filter(|(_, dir)| dir.allocated >= SMALLEST)
        .filter_map(|(id, dir)| inspect(tree, machine, id, dir))
        .collect()
}

pub(crate) fn inspect(tree: &Tree, machine: &Machine, id: DirId, dir: &Dir) -> Option<Candidate> {
    let path = tree.path(id);
    let locks = match dir.name.to_str()? {
        "node_modules" => NODE,
        ".venv" | "venv" if dir.markers.has(Markers::PYVENV) => PYTHON,
        "target" if path.join("CACHEDIR.TAG").is_file() => RUST,
        _ => return None,
    };
    let parent = dir.parent?;
    if !in_visible_project(&tree.path(parent), &machine.home) {
        return None;
    }
    let project = tree
        .up(parent)
        .find(|p| tree.dir(*p).markers.has(Markers::GIT_DIR))
        .filter(|p| tree.path(*p) != machine.home)
        .unwrap_or(parent);
    let project_path = tree.path(project);
    let changed = last_work(tree, project, &project_path);
    // Without any date there is no proof that the project is old.
    if machine.days_since(changed?) < STALE_DAYS {
        return None;
    }

    let restore = restore(&tree.path(parent), &project_path, locks);
    let mut evidence = Evidence::new(restore, machine.usage(&path));
    if tree.dir(project).markers.has(Markers::GIT_DIR) {
        match git::has_tracked_files(&project_path, &path) {
            Ok(false) => {}
            Ok(true) => evidence.holds.push(Hold::TrackedByGit),
            Err(_) => evidence.doubts.push(Doubt::GitCheckFailed),
        }
    }
    let place = path.strip_prefix(project_path.parent()?).ok()?;
    let mut candidate = Candidate::in_tree(
        Kind::ProjectDependencies,
        place.to_string_lossy().into_owned(),
        tree,
        id,
        evidence,
    );
    candidate.modified = changed;
    Some(candidate)
}

/// Programs keep their own `node_modules` in hidden folders, `Library` and, on Linux, `snap`.
pub(crate) fn in_visible_project(path: &Path, home: &Path) -> bool {
    path.strip_prefix(home).is_ok_and(|p| {
        !p.starts_with("Library")
            && !p.starts_with("snap")
            && p.components().all(|c| {
                let name = c.as_os_str().to_string_lossy();
                !name.starts_with('.') && !is_rebuildable(Path::new(c.as_os_str()))
            })
    })
}

/// Newest change to the project's own files or its git history.
pub(crate) fn last_work(tree: &Tree, project: DirId, path: &Path) -> Option<i64> {
    let files = tree.modified_except(project, &|d| {
        d.name == ".git" || d.name == "target" || is_rebuildable(Path::new(&d.name))
    });
    let commit = fs::metadata(path.join(".git/logs/HEAD"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64);
    files.max(commit)
}

/// Looks for a lockfile next to the dependencies and up to the project root.
fn restore(from: &Path, project: &Path, locks: &[(&str, &str)]) -> Restore {
    from.ancestors()
        .take_while(|a| a.starts_with(project))
        .flat_map(|a| {
            locks
                .iter()
                .map(move |(file, command)| (PathBuf::from(a).join(file), command))
        })
        .find(|(file, _)| file.is_file())
        .map_or(Restore::NotKnown, |(_, command)| {
            Restore::Command((*command).to_owned())
        })
}
