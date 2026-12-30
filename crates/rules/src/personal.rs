//! The user's own files. Only the user can judge them, so they are always a question.

use std::path::{Path, PathBuf};

use freespace_scan::{Class, DirId, Tree};
use freespace_verdict::{Evidence, Restore};

use crate::{
    Candidate, Kind, Location, Machine, Topic,
    deps::in_visible_project,
    places::{self, Place},
};

const SMALLEST: u64 = 100_000_000;
/// Deeper down only really big files are shown on their own.
const SMALLEST_DEEP: u64 = 500_000_000;

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let children = |path: &Path| tree.find(path).map_or(&[][..], |id| tree.children(id));
    let places = places::of(&machine.home);
    let is_place = |path: &Path| places.iter().any(|(_, folder)| folder == path);
    let in_places = places.iter().flat_map(|(_, folder)| children(folder));
    let in_home = children(&machine.home).iter().filter(|id| {
        let name = tree.dir(**id).name.to_string_lossy();
        // Programs may live in the home folder too, and have their own detector.
        !name.starts_with('.')
            // Snap keeps data of its programs in a visible folder.
            && !["Library", "Applications", "AppData", "snap"].contains(&name.as_ref())
            && !is_place(&machine.home.join(name.as_ref()))
    });
    let folders = in_places
        .chain(in_home)
        .filter(|id| tree.dir(**id).allocated >= SMALLEST)
        .map(|id| folder(tree, machine, &places, *id));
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
            topic: topic(&path, Class::of(&file.name), &places),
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

fn folder(tree: &Tree, machine: &Machine, places: &[(Place, PathBuf)], id: DirId) -> Candidate {
    let (dir, path) = (tree.dir(id), tree.path(id));
    let evidence = Evidence::new(Restore::NotKnown, machine.usage(&path));
    let name = dir.name.to_string_lossy().into_owned();
    Candidate {
        topic: topic(&path, dir.class(), places),
        ..Candidate::in_tree(Kind::Personal, name, tree, id, evidence)
    }
}

fn topic(path: &Path, class: Option<Class>, places: &[(Place, PathBuf)]) -> Option<Topic> {
    let is_download =
        |(place, folder): &(Place, PathBuf)| *place == Place::Downloads && path.starts_with(folder);
    if places.iter().any(is_download) {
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
