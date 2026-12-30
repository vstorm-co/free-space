//! Big files inside projects that git does not keep: recordings, data, results of builds.
//! Nothing tells what they are worth, so they are always a question.

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
};

use freespace_scan::{DirId, Markers, Tree};
use freespace_verdict::{Doubt, Evidence, Restore};

use crate::{
    Candidate, Kind, Location, Machine, Topic,
    deps::{in_visible_project, is_checkout},
    is_rebuildable,
    worktrees::holds_repository,
};

const SMALLEST: u64 = 100_000_000;
/// `git status` reads the disk heavily, so only a few run at once.
const PARALLEL: usize = 4;

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let todo: Vec<DirId> = tree
        .iter()
        .filter(|(_, dir)| dir.allocated >= SMALLEST)
        .filter(|(id, _)| is_checkout(tree, *id))
        .filter(|(id, dir)| {
            let path = tree.path(*id);
            let is_worktree = dir.markers.has(Markers::GIT_FILE);
            path != machine.home
                && path.starts_with(&machine.home)
                && (is_worktree || in_visible_project(&path, &machine.home))
        })
        // Git has to read the whole project, so ask only when there is something to find.
        .filter(|(id, _)| own_size(tree, *id) >= SMALLEST)
        .map(|(id, _)| id)
        .collect();
    let todo = Mutex::new(todo.into_iter());
    let next = || {
        todo.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .next()
    };
    thread::scope(|scope| {
        let workers: Vec<_> = (0..PARALLEL)
            .map(|_| {
                scope.spawn(|| {
                    let mut found = vec![];
                    while let Some(project) = next() {
                        found.extend(in_project(tree, machine, project));
                    }
                    found
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| {
                w.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

/// Without git's own data, dependencies and other projects inside.
fn own_size(tree: &Tree, id: DirId) -> u64 {
    let others: u64 = tree
        .children(id)
        .iter()
        .map(|child| {
            let dir = tree.dir(*child);
            if is_apart(tree, *child) {
                dir.allocated
            } else {
                dir.allocated - own_size(tree, *child)
            }
        })
        .sum();
    tree.dir(id).allocated.saturating_sub(others)
}

fn is_apart(tree: &Tree, id: DirId) -> bool {
    let dir = tree.dir(id);
    dir.name == ".git"
        || dir.markers.has(Markers::GIT_DIR)
        || dir.markers.has(Markers::GIT_FILE)
        || is_rebuildable(Path::new(&dir.name))
}

fn in_project(tree: &Tree, machine: &Machine, project: DirId) -> Vec<Candidate> {
    let root = tree.path(project);
    // Without an answer the project is still listed as a whole.
    let Ok(outside) = crate::git::outside(&root) else {
        return vec![];
    };
    let mut found = vec![];
    for path in outside.iter().map(|inside| root.join(inside)) {
        if let Some(id) = tree.find(&path) {
            folders(tree, id, &mut |id| {
                let dir = tree.dir(id);
                let mut evidence = evidence(machine, &tree.path(id));
                if dir.secrets > 0 {
                    evidence
                        .doubts
                        .push(Doubt::MayHoldSecrets { files: dir.secrets });
                }
                let name = name(&root, &tree.path(id));
                found.push(Candidate {
                    topic: Some(Topic::OutsideGit),
                    ..Candidate::in_tree(Kind::Personal, name, tree, id, evidence)
                });
            });
        } else if let Some(file) = tree.large_files.iter().find(|file| {
            path.file_name() == Some(&file.name) && tree.path(file.dir).join(&file.name) == path
        }) {
            found.push(Candidate {
                allocated: file.allocated,
                modified: Some(file.modified),
                topic: Some(Topic::OutsideGit),
                ..Candidate::new(
                    Kind::Personal,
                    name(&root, &path),
                    Location::Path(path.clone()),
                    evidence(machine, &path),
                )
            });
        }
    }
    found
}

/// The folder itself, or its parts when other projects live inside.
fn folders(tree: &Tree, id: DirId, add: &mut dyn FnMut(DirId)) {
    if is_apart(tree, id) || own_size(tree, id) < SMALLEST || is_rebuildable(&tree.path(id)) {
        return;
    }
    if holds_repository(tree, id) {
        for child in tree.children(id) {
            folders(tree, *child, add);
        }
    } else {
        add(id);
    }
}

fn evidence(machine: &Machine, path: &Path) -> Evidence {
    let mut evidence = Evidence::new(Restore::NotKnown, machine.usage(path));
    evidence.doubts.push(Doubt::NotInGit);
    evidence
}

/// Starts with the name of the project.
fn name(project: &Path, path: &Path) -> String {
    let inside: PathBuf = path
        .strip_prefix(project.parent().unwrap_or(project))
        .unwrap_or(path)
        .to_path_buf();
    inside.to_string_lossy().into_owned()
}
