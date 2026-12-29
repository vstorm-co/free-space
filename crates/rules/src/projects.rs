//! The user's repositories, without the parts reported on their own.

use freespace_scan::{DirId, Markers, Tree};
use freespace_verdict::{Doubt, Evidence, Hold, Restore};

use crate::{
    Candidate, Kind, LONG_UNUSED, Machine,
    deps::{in_visible_project, last_work},
};

const SMALLEST: u64 = 50_000_000;

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let is_repository =
        |id: DirId| tree.dir(id).markers.has(Markers::GIT_DIR) && tree.path(id) != machine.home;
    tree.iter()
        .filter(|(id, dir)| dir.allocated >= SMALLEST && is_repository(*id))
        .filter(|(id, _)| !tree.up(*id).skip(1).any(is_repository))
        .filter(|(id, _)| in_visible_project(&tree.path(*id), &machine.home))
        .map(|(id, dir)| {
            let path = tree.path(id);
            let changed = last_work(tree, id, &path);
            let mut evidence = Evidence::new(Restore::NotKnown, machine.usage(&path));
            match changed.map(|time| machine.days_since(time)) {
                None => evidence.doubts.push(Doubt::NoSignOfUse),
                Some(days) if days >= LONG_UNUSED => {
                    evidence.doubts.push(Doubt::NotUsedFor { days });
                }
                Some(days) => evidence.holds.push(Hold::UsedLately { days }),
            }
            let name = dir.name.to_string_lossy().into_owned();
            Candidate {
                modified: changed,
                ..Candidate::in_tree(Kind::Project, name, tree, id, evidence)
            }
        })
        .collect()
}
