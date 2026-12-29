//! The user's own files. Only the user can judge them, so they are always a question.

use std::path::Path;

use freespace_scan::{Class, DirId, Tree};
use freespace_verdict::{Evidence, Restore};

use crate::{Candidate, Kind, Location, Machine, Topic, deps::in_visible_project};

const PLACES: [&str; 6] = [
    "Desktop",
    "Documents",
    "Downloads",
    "Movies",
    "Music",
    "Pictures",
];
const SMALLEST: u64 = 100_000_000;
/// Deeper down only really big files are shown on their own.
const SMALLEST_DEEP: u64 = 500_000_000;

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let children = |path: &Path| tree.find(path).map_or(&[][..], |id| tree.children(id));
    let in_places = PLACES
        .iter()
        .flat_map(|place| children(&machine.home.join(place)));
    let in_home = children(&machine.home).iter().filter(|id| {
        let name = tree.dir(**id).name.to_string_lossy();
        // Programs may live in the home folder too, and have their own detector.
        !name.starts_with('.')
            && !["Library", "Applications"].contains(&name.as_ref())
            && !PLACES.contains(&name.as_ref())
    });
    let folders = in_places
        .chain(in_home)
        .filter(|id| tree.dir(**id).allocated >= SMALLEST)
        .map(|id| folder(tree, machine, *id));
    let files = tree.large_files.iter().filter_map(|file| {
        let dir = tree.path(file.dir);
        if !in_visible_project(&dir, &machine.home) {
            return None;
        }
        let in_place = dir.parent() == Some(&machine.home);
        if file.allocated < SMALLEST_DEEP && !in_place {
            return None;
        }
        let path = dir.join(&file.name);
        let evidence = Evidence::new(Restore::NotKnown, machine.usage(&path));
        Some(Candidate {
            allocated: file.allocated,
            modified: Some(file.modified),
            topic: topic(&path, Class::of(&file.name), machine),
            ..Candidate::new(
                Kind::Personal,
                file.name.to_string_lossy().into_owned(),
                Location::Path(path),
                evidence,
            )
        })
    });
    folders.chain(files).collect()
}

fn folder(tree: &Tree, machine: &Machine, id: DirId) -> Candidate {
    let (dir, path) = (tree.dir(id), tree.path(id));
    let evidence = Evidence::new(Restore::NotKnown, machine.usage(&path));
    let name = dir.name.to_string_lossy().into_owned();
    Candidate {
        topic: topic(&path, dir.class(), machine),
        ..Candidate::in_tree(Kind::Personal, name, tree, id, evidence)
    }
}

fn topic(path: &Path, class: Option<Class>, machine: &Machine) -> Option<Topic> {
    if path.starts_with(machine.home.join("Downloads")) {
        return Some(Topic::Downloads);
    }
    class.map(|class| match class {
        Class::Video => Topic::Videos,
        Class::Photo => Topic::Photos,
        Class::Audio => Topic::Audio,
        Class::Document => Topic::Documents,
        Class::Archive => Topic::Archives,
    })
}
