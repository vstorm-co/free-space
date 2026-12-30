use std::{
    io,
    path::{Path, PathBuf},
    time::Instant,
};

use freespace_scan::{ScanOptions, Tree, scan};
use freespace_verdict::{Doubt, judge};

use crate::{
    ASKING_AGAIN, Candidate, Catalog, Kind, Location, Machine, browser, deps, docker, environments,
    git, known, rest, worktrees,
};

/// Looks at one candidate again, as it is now. `None` when it is gone or no longer
/// qualifies, and for kinds that are always left to the user.
///
/// # Errors
/// Fails when the folder cannot be read.
pub fn recheck(
    candidate: &Candidate,
    machine: &Machine,
    catalog: &Catalog,
) -> io::Result<Option<Candidate>> {
    let path = match &candidate.location {
        Location::Docker(_) => {
            let found = docker::find(machine).candidates;
            return Ok(found.into_iter().find(|c| c.location == candidate.location));
        }
        Location::Path(path) => path,
    };
    let root = match candidate.kind {
        Kind::ProjectDependencies => project_of(path, &machine.home),
        _ => path.clone(),
    };
    let tree = match scan(&root, &ScanOptions::default()) {
        Ok(tree) => tree,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut found = look(candidate.kind, path, &tree, machine, catalog);
    if let Some(found) = &mut found {
        // The links are outside this folder, so only the whole scan could see them.
        let linked = Doubt::Costly {
            reason: environments::LINKED.into(),
        };
        if candidate.evidence.doubts.contains(&linked) && !found.evidence.doubts.contains(&linked) {
            found.evidence.doubts.push(linked);
            found.verdict = judge(&found.evidence);
        }
        crate::ask_usage(found, machine, &mut |path| {
            machine.ask_usage(path, Instant::now() + ASKING_AGAIN)
        });
        crate::measure_exclusive(found, None);
    }
    Ok(found)
}

fn look(
    kind: Kind,
    path: &Path,
    tree: &Tree,
    machine: &Machine,
    catalog: &Catalog,
) -> Option<Candidate> {
    // Not found when the path has become a symbolic link to somewhere else.
    let id = tree.find(path)?;
    match kind {
        Kind::Worktree => {
            let git_dir = git::worktree_git_dir(path)?;
            Some(worktrees::inspect(tree, machine, id, &git_dir))
        }
        Kind::Known => known::find(tree, machine, catalog)
            .into_iter()
            .find(|c| c.path() == Some(path))
            .or_else(|| browser::inspect(tree, machine, id))
            .or_else(|| rest::inspect_cache(tree, machine, id)),
        Kind::ProjectDependencies => deps::inspect(tree, machine, id, tree.dir(id)),
        Kind::Docker
        | Kind::Personal
        | Kind::Orphan
        | Kind::Project
        | Kind::Program
        | Kind::AppData
        | Kind::System => None,
    }
}

/// The nearest repository above the dependencies, or the folder that holds them.
fn project_of(path: &Path, home: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or(path);
    parent
        .ancestors()
        .take_while(|a| a.starts_with(home) && *a != home)
        .find(|a| a.join(".git").is_dir() || git::worktree_git_dir(a).is_some())
        .unwrap_or(parent)
        .to_path_buf()
}
