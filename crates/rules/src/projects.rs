//! The user's repositories, without the parts reported on their own.

use std::path::{Path, PathBuf};

use freespace_scan::{DirId, Markers, Tree};
use freespace_verdict::{Doubt, Evidence, Hold, Restore, Usage};

use crate::{
    Candidate, Kind, LONG_UNUSED, Machine,
    deps::{in_visible_project, last_work},
    git,
    worktrees::{holds_repository, unsaved},
};

const SMALLEST: u64 = 50_000_000;
/// Days after which a second clone of the same repository is a question.
const COPY_UNUSED: u32 = 7;

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let is_repository =
        |id: DirId| tree.dir(id).markers.has(Markers::GIT_DIR) && tree.path(id) != machine.home;
    let all: Vec<_> = tree
        .iter()
        .filter(|(id, _)| is_repository(*id))
        .filter(|(id, _)| !tree.up(*id).skip(1).any(is_repository))
        .filter(|(id, _)| in_visible_project(&tree.path(*id), &machine.home))
        .map(|(id, _)| {
            let path = tree.path(id);
            Project {
                id,
                changed: last_work(tree, id, &path),
                server: git::server(&path),
                path,
            }
        })
        .collect();
    all.iter()
        .filter(|project| tree.dir(project.id).allocated >= SMALLEST)
        .map(|project| inspect(tree, machine, project, &all))
        .collect()
}

struct Project {
    id: DirId,
    path: PathBuf,
    changed: Option<i64>,
    server: Option<String>,
}

fn inspect(tree: &Tree, machine: &Machine, project: &Project, all: &[Project]) -> Candidate {
    let Project { id, path, .. } = project;
    let mut evidence = Evidence::new(Restore::NotKnown, machine.usage(path));
    let days = project.changed.map(|time| machine.days_since(time));
    let main = main_copy(project, all).filter(|_| days.is_some_and(|d| d >= COPY_UNUSED));
    if let Some(main) = main {
        evidence.doubts.push(Doubt::CopyOfProject {
            project: name(&main.path),
        });
    }
    match days {
        None => evidence.doubts.push(Doubt::NoSignOfUse),
        Some(days) if days >= LONG_UNUSED || main.is_some() => {
            evidence.doubts.push(Doubt::NotUsedFor { days });
            // Git reads the whole project, so it is asked only about these.
            if evidence.usage == Usage::Idle {
                look_for_copy(tree, *id, path, &mut evidence);
            }
        }
        Some(days) => evidence.holds.push(Hold::UsedLately { days }),
    }
    Candidate {
        modified: project.changed,
        ..Candidate::in_tree(Kind::Project, name(path), tree, *id, evidence)
    }
}

/// Another clone of the same repository with newer work, if there is one.
fn main_copy<'a>(project: &Project, all: &'a [Project]) -> Option<&'a Project> {
    project.server.as_ref()?;
    all.iter()
        .filter(|other| other.server == project.server && other.changed > project.changed)
        .max_by_key(|other| other.changed)
}

fn name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Finds out whether the server has everything, or what would be lost.
fn look_for_copy(tree: &Tree, id: DirId, path: &Path, evidence: &mut Evidence) {
    let before = evidence.doubts.len();
    if path.join(".git/modules").exists() {
        evidence.doubts.push(Doubt::HasSubmodules);
    }
    if path.join(".git/worktrees").exists() || holds_repository(tree, id) {
        evidence.doubts.push(Doubt::HoldsRepository);
    }
    match (
        unsaved(path),
        git::unwatched_files(path),
        git::is_pushed(path),
    ) {
        (Ok(unsaved), Ok(unwatched), Ok(pushed)) => {
            let files = unsaved.changed + unsaved.save_first.len();
            if files > 0 {
                evidence.doubts.push(Doubt::FilesOnlyHere { files });
            }
            if unwatched > 0 {
                evidence
                    .doubts
                    .push(Doubt::GitIgnoresChanges { files: unwatched });
            }
            if !pushed {
                evidence.doubts.push(Doubt::CommitsOnlyInLocalBranch);
            }
        }
        _ => evidence.doubts.push(Doubt::GitCheckFailed),
    }
    if evidence.doubts.len() == before {
        evidence.restore = Restore::Command("git clone".into());
    }
}
