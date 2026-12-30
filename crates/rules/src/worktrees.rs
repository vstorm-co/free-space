//! Linked git worktrees, mostly left behind by coding agents.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    thread,
};

use freespace_scan::{DirId, Markers, Tree};
use freespace_verdict::{Doubt, Evidence, Hold, Restore, Verdict};

use crate::{
    Candidate, DeadWorktrees, Kind, Machine,
    git::{self, CommitHome},
    is_in_rebuildable,
};

/// An agent may pause between commands, so fresh work is not up for removal.
const RECENT_DAYS: u32 = 2;
/// `git status` reads the disk heavily, so only a few run at once.
const PARALLEL: usize = 4;

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let todo: Vec<(DirId, PathBuf)> = tree
        .iter()
        .filter(|(_, dir)| dir.markers.has(Markers::GIT_FILE))
        .map(|(id, _)| (id, tree.path(id)))
        // Removal works only inside the home folder.
        .filter(|(_, path)| path.starts_with(&machine.home))
        .filter_map(|(id, path)| git::worktree_git_dir(&path).map(|git_dir| (id, git_dir)))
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
                    while let Some((id, git_dir)) = next() {
                        found.push(inspect(tree, machine, id, &git_dir));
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

pub(crate) fn inspect(tree: &Tree, machine: &Machine, id: DirId, git_dir: &Path) -> Candidate {
    let path = tree.path(id);
    let mut evidence = Evidence::new(
        Restore::Command("git worktree add".into()),
        machine.usage(&path),
    );
    if let Some(days) = tree.dir(id).modified.map(|m| machine.days_since(m))
        && days < RECENT_DAYS
    {
        evidence.doubts.push(Doubt::ChangedRecently { days });
    }
    if git_dir.join("locked").exists() {
        evidence.holds.push(Hold::LockedWorktree);
    }
    if git::operation_in_progress(git_dir) {
        evidence.holds.push(Hold::GitOperationInProgress);
    }
    // Submodules keep their own commits, which the checks below do not see.
    if git_dir.join("modules").exists() {
        evidence.doubts.push(Doubt::HasSubmodules);
    }
    if holds_repository(tree, id) {
        evidence.doubts.push(Doubt::HoldsRepository);
    }
    if check_git(&path, &mut evidence).is_err() {
        evidence.doubts.push(Doubt::GitCheckFailed);
    }
    let saved: u64 = evidence
        .save_first
        .iter()
        .map(|p| size(tree, &path.join(p)))
        .sum();
    let mut candidate = Candidate::in_tree(Kind::Worktree, name(&path), tree, id, evidence);
    // `<project>/.git/worktrees/<name>`
    candidate.worktree_of = git_dir
        .ancestors()
        .nth(3)
        .and_then(Path::file_name)
        .map(|project| project.to_string_lossy().into_owned());
    // Saved files move elsewhere on the same disk, so they free nothing.
    // Nothing is saved from the ones that are not safe.
    if matches!(candidate.verdict, Verdict::Safe { .. }) {
        candidate.allocated = candidate.allocated.saturating_sub(saved);
    }
    candidate
}

/// Agents may start worktrees inside a worktree. Moving or removing the outer one breaks them.
pub(crate) fn holds_repository(tree: &Tree, id: DirId) -> bool {
    tree.children(id).iter().any(|child| {
        let markers = tree.dir(*child).markers;
        markers.has(Markers::GIT_FILE)
            || markers.has(Markers::GIT_DIR)
            || holds_repository(tree, *child)
    })
}

/// Unsaved work in a worktree at this moment.
#[derive(Debug, PartialEq, Eq)]
pub struct Unsaved {
    pub changed: usize,
    /// Ignored files that no tool can recreate.
    pub save_first: Vec<PathBuf>,
}

/// # Errors
/// Fails when git cannot read the worktree.
pub fn unsaved(path: &Path) -> io::Result<Unsaved> {
    let status = git::status(path)?;
    Ok(Unsaved {
        changed: status.changed,
        save_first: status
            .ignored
            .into_iter()
            .filter(|p| !is_in_rebuildable(path, p))
            .collect(),
    })
}

fn check_git(path: &Path, evidence: &mut Evidence) -> io::Result<()> {
    let unsaved = unsaved(path)?;
    if unsaved.changed > 0 {
        evidence.holds.push(Hold::UnsavedChanges {
            files: unsaved.changed,
        });
    }
    evidence.save_first = unsaved.save_first;
    let files = git::unwatched_files(path)?;
    if files > 0 {
        evidence.doubts.push(Doubt::GitIgnoresChanges { files });
    }
    // Stashes belong to the whole repository and survive the removal of a worktree.
    match git::commit_home(path)? {
        CommitHome::Remote => {}
        CommitHome::LocalBranch => evidence.doubts.push(Doubt::CommitsOnlyInLocalBranch),
        CommitHome::Nowhere => evidence.holds.push(Hold::CommitsOnlyHere),
    }
    Ok(())
}

fn size(tree: &Tree, path: &Path) -> u64 {
    match tree.find(path) {
        Some(id) => tree.dir(id).allocated,
        None => fs::symlink_metadata(path).map_or(0, |m| m.len()),
    }
}

/// Agents nest the checkout as `worktrees/<task>/<repository>`; the task tells more.
fn name(path: &Path) -> String {
    let mut parts = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    let task = parts
        .by_ref()
        .find(|p| p == "worktrees")
        .and_then(|_| parts.next());
    task.or_else(|| path.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

pub(crate) fn dead(tree: &Tree) -> Vec<DeadWorktrees> {
    let mut all: Vec<_> = tree
        .iter()
        .filter(|(_, dir)| dir.markers.has(Markers::GIT_DIR))
        .filter_map(|(id, _)| {
            let repository = tree.path(id);
            let entries = fs::read_dir(repository.join(".git/worktrees")).ok()?;
            let missing: Vec<PathBuf> = entries
                .flatten()
                .filter(|e| !e.path().join("locked").exists())
                .filter_map(|e| fs::read_to_string(e.path().join("gitdir")).ok())
                .filter_map(|text| Path::new(text.trim()).parent().map(Path::to_path_buf))
                .filter(|p| p.is_absolute() && matches!(p.try_exists(), Ok(false)))
                .collect();
            (!missing.is_empty()).then_some(DeadWorktrees {
                repository,
                missing,
            })
        })
        .collect();
    all.sort_by(|a, b| a.repository.cmp(&b.repository));
    all
}
