//! Settings and data of programs that are no longer installed.
//!
//! Not finding a program is weak evidence, so an orphan is always a question.

use freespace_scan::{DirId, Markers, Tree};
use freespace_verdict::{Doubt, Evidence, Restore};

use crate::{Candidate, Catalog, Kind, Machine, machine::first_word};

/// Outside the home folder itself, small leftovers are too many to be worth a question.
const SMALLEST_NESTED: u64 = 20_000_000;

pub(crate) fn find(tree: &Tree, machine: &Machine, catalog: &Catalog) -> Vec<Candidate> {
    let children = |path: &str| {
        tree.find(&machine.home.join(path))
            .map_or(&[][..], |id| tree.children(id))
    };
    let hidden = tree
        .find(&machine.home)
        .map_or(&[][..], |id| tree.children(id))
        .iter()
        .filter(|id| tree.dir(**id).name.to_string_lossy().starts_with('.'));
    let nested = [
        ".local/share",
        ".cache",
        ".var/app",
        "Library/Application Support",
        "Library/Containers",
    ]
    .into_iter()
    .flat_map(children)
    .filter(|id| tree.dir(**id).allocated >= SMALLEST_NESTED);
    hidden
        .chain(nested)
        .filter(|id| !has_owner(&tree.dir(**id).name.to_string_lossy(), machine, catalog))
        .map(|id| candidate(tree, machine, *id))
        .collect()
}

fn candidate(tree: &Tree, machine: &Machine, id: DirId) -> Candidate {
    let dir = tree.dir(id);
    let mut evidence = Evidence::new(Restore::NotKnown, machine.usage(&tree.path(id)));
    evidence
        .doubts
        .push(owner_doubt(&dir.name.to_string_lossy(), tree, machine));
    if dir.secrets > 0 {
        evidence
            .doubts
            .push(Doubt::MayHoldSecrets { files: dir.secrets });
    }
    Candidate::in_tree(
        Kind::Orphan,
        dir.name.to_string_lossy().into_owned(),
        tree,
        id,
        evidence,
    )
}

/// A shared first word is a hint, not proof, so it changes the question and not the verdict.
fn owner_doubt(name: &str, tree: &Tree, machine: &Machine) -> Doubt {
    let word = first_word(name);
    if word.len() < 2 {
        return Doubt::OwnerNotFound;
    }
    if let Some(program) = machine.apps.iter().find(|a| first_word(&a.name) == word) {
        return Doubt::MayBelongToProgram {
            program: program.name.clone(),
        };
    }
    tree.iter()
        .filter(|(_, dir)| dir.markers.has(Markers::GIT_DIR))
        .find(|(_, dir)| dir.name.to_string_lossy().to_lowercase() == word)
        .map_or(Doubt::OwnerNotFound, |(id, _)| Doubt::MayBelongToProject {
            path: tree.path(id),
        })
}

fn has_owner(name: &str, machine: &Machine, catalog: &Catalog) -> bool {
    if catalog.owners.protected.contains(name) || name.starts_with("com.apple.") {
        return true;
    }
    // Extensions of a program add a word to its identifier.
    if machine
        .apps
        .iter()
        .any(|a| a.id.as_deref().is_some_and(|id| name.starts_with(id)))
    {
        return true;
    }
    let bare = name.trim_start_matches('.');
    // `.claude-server-commander` belongs with `claude`. Short stems match too much.
    let stem = bare.split(['-', '_', '.']).next().filter(|s| s.len() >= 4);
    let aliases = catalog
        .owners
        .aliases
        .get(name)
        .into_iter()
        .flatten()
        .map(String::as_str);
    aliases
        .chain([bare])
        .chain(stem)
        .any(|n| machine.has_program(n))
}
