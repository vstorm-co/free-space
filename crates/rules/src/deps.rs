//! Installed dependencies and build files of projects. Those of a project with fresh work
//! are a question, because the next build has to make them again.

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
/// In a project with fresh work only this much is worth a question.
const SMALLEST_ACTIVE: u64 = 100_000_000;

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
const NEXT: &[(&str, &str)] = &[("package.json", "next build")];
const NUXT: &[(&str, &str)] = &[("package.json", "nuxt build")];

const GRADLE: &[(&str, &str)] = &[
    ("build.gradle", "gradle build"),
    ("build.gradle.kts", "gradle build"),
];
const SWIFT: &[(&str, &str)] = &[("Package.swift", "swift build")];

/// Written by checkers and bundlers, which make them again without being asked.
const CACHES: [&str; 5] = [
    ".mypy_cache",
    ".pytest_cache",
    ".ruff_cache",
    ".turbo",
    ".parcel-cache",
];

/// A quick look at the path alone.
pub(crate) fn may_be_dependencies(path: &Path, home: &Path) -> bool {
    let name = path.file_name().unwrap_or_default();
    ["node_modules", ".venv", "venv", "target", ".next", ".nuxt"]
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
        ".next" => NEXT,
        ".nuxt" => NUXT,
        // `build` alone may be anything, so the file that makes it has to be next to it.
        "build"
            if GRADLE
                .iter()
                .any(|(file, _)| path.with_file_name(file).is_file()) =>
        {
            GRADLE
        }
        ".build" if path.join("workspace-state.json").is_file() => SWIFT,
        name if CACHES.contains(&name) || is_xcode_data(tree, id) => &[],
        _ => return None,
    };
    let parent = dir.parent?;
    if !in_code(tree, parent, &machine.home) {
        return None;
    }
    let project = tree
        .up(parent)
        .find(|p| is_checkout(tree, *p))
        .filter(|p| tree.path(*p) != machine.home)
        .unwrap_or(parent);
    let project_path = tree.path(project);
    let changed = last_work(tree, project, &project_path);
    // Without any date there is no proof that the project is old.
    let days = machine.days_since(changed?);
    let active = days < STALE_DAYS;
    if active && dir.allocated < SMALLEST_ACTIVE {
        return None;
    }

    let restore = if locks.is_empty() {
        Restore::Automatic
    } else {
        restore(&tree.path(parent), &project_path, locks)
    };
    if active && restore == Restore::NotKnown {
        return None;
    }
    let mut evidence = Evidence::new(restore, machine.usage(&path));
    if active {
        evidence.doubts.push(Doubt::ChangedRecently { days });
    }
    if is_checkout(tree, project) {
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

/// What `xcodebuild` keeps where it was told to, told by the folders it always makes.
fn is_xcode_data(tree: &Tree, id: DirId) -> bool {
    ["Build", "ModuleCache.noindex", "Logs"]
        .iter()
        .all(|name| tree.child(id, name).is_some())
}

/// A repository or a linked worktree.
pub(crate) fn is_checkout(tree: &Tree, id: DirId) -> bool {
    let markers = tree.dir(id).markers;
    markers.has(Markers::GIT_DIR)
        || markers.has(Markers::GIT_FILE) && git::worktree_git_dir(&tree.path(id)).is_some()
}

/// Agents keep worktrees in hidden folders, and what is in them is still the user's code.
fn in_code(tree: &Tree, id: DirId, home: &Path) -> bool {
    let path = tree.path(id);
    in_visible_project(&path, home)
        || path.starts_with(home)
            && tree
                .up(id)
                .find(|above| tree.dir(*above).markers.has(Markers::GIT_FILE))
                .is_some_and(|above| {
                    is_checkout(tree, above) && in_visible_project(&path, &tree.path(above))
                })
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
    let git_dir = git::worktree_git_dir(path).unwrap_or_else(|| path.join(".git"));
    let commit = fs::metadata(git_dir.join("logs/HEAD"))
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
