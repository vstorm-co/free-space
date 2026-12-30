//! The user's own files. Only the user can judge them, so they are always a question.

use std::path::{Path, PathBuf};

use freespace_scan::{Class, DirId, LargeFile, Markers, Tree};
use freespace_verdict::{Doubt, Evidence, Restore, Usage, judge};

use crate::{
    Candidate, Kind, Location, Machine, Topic,
    deps::in_visible_project,
    is_rebuildable,
    machine::normalise,
    places::{self, Place},
};

const SMALLEST: u64 = 100_000_000;
/// Deeper down only really big files are shown on their own.
const SMALLEST_DEEP: u64 = 500_000_000;
/// Folders at least this big are also shown in parts, because one answer is too little.
const SPLIT: u64 = 1_000_000_000;
const SMALLEST_PART: u64 = 500_000_000;
/// A folder with newer files is something the user works on, so it says when it changed.
const RECENT_DAYS: u32 = 7;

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
    let folders: Vec<_> = in_places
        .chain(in_home)
        .copied()
        .filter(|id| tree.dir(*id).allocated >= SMALLEST)
        .collect();
    let mut found: Vec<_> = folders
        .iter()
        .filter(|id| tree.dir(**id).allocated >= SPLIT && can_be_split(tree, **id))
        .flat_map(|id| parts(tree, machine, &places, *id))
        .collect();
    // The deepest first: an outer one is counted without the parts inside.
    found.sort_by_key(|c| std::cmp::Reverse(c.path().map(|p| p.components().count())));
    found.extend(folders.iter().map(|id| folder(tree, machine, &places, *id)));
    let files = tree.large_files.iter().filter_map(|file| {
        let dir = tree.path(file.dir);
        if !in_visible_project(&dir, &machine.home) {
            return None;
        }
        let in_place = dir.parent() == Some(&machine.home);
        if file.allocated < SMALLEST_DEEP && !in_place {
            return None;
        }
        Some(single(file, dir.join(&file.name), machine, &places))
    });
    found.extend(files);
    found
}

fn single(
    file: &LargeFile,
    path: PathBuf,
    machine: &Machine,
    places: &[(Place, PathBuf)],
) -> Candidate {
    let mut evidence = Evidence::new(Restore::NotKnown, machine.usage(&path));
    if let Some(program) = installed_from(&path, machine) {
        evidence.restore = Restore::Command("download it again".into());
        evidence.doubts.push(Doubt::AlreadyInstalled { program });
    }
    Candidate {
        allocated: file.allocated,
        modified: Some(file.modified),
        topic: topic(&path, Class::of(&file.name), places),
        ..Candidate::new(
            Kind::Personal,
            file.name.to_string_lossy().into_owned(),
            Location::Path(path),
            evidence,
        )
    }
}

/// Repositories have their own detectors. A dot in the name may mean a package that
/// a program needs whole, such as a film project or a photo library.
fn can_be_split(tree: &Tree, id: DirId) -> bool {
    let dir = tree.dir(id);
    !dir.name.to_string_lossy().contains('.')
        && !is_rebuildable(Path::new(&dir.name))
        && !dir.markers.has(Markers::GIT_DIR)
        && !dir.markers.has(Markers::GIT_FILE)
}

/// Big folders and files inside one folder of the user.
fn parts(
    tree: &Tree,
    machine: &Machine,
    places: &[(Place, PathBuf)],
    top: DirId,
) -> Vec<Candidate> {
    let around = tree.path(top);
    let working = match machine.usage(&around) {
        Usage::InUse { by } => Some(Doubt::UsedAround { by }),
        Usage::Idle | Usage::NotChecked => None,
    };
    // Each folder with the size of the nearest one that is listed.
    let (mut open, mut found) = (vec![(top, tree.dir(top).allocated)], vec![]);
    while let Some((id, listed)) = open.pop() {
        for child in tree.children(id).iter().copied() {
            if !can_be_split(tree, child) {
                continue;
            }
            let size = tree.dir(child).allocated;
            // One that fills nearly all of the listed folder says nothing new.
            if size < SMALLEST_PART || size / 9 > listed / 10 {
                open.push((child, listed));
                continue;
            }
            open.push((child, size));
            let path = tree.path(child);
            let mut part = folder(tree, machine, places, child);
            part.name = path
                .strip_prefix(around.parent().unwrap_or(&around))
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            found.push(part);
        }
        for file in tree.large_files.iter().filter(|file| file.dir == id) {
            if file.allocated / 9 <= listed / 10 {
                found.push(single(
                    file,
                    tree.path(id).join(&file.name),
                    machine,
                    places,
                ));
            }
        }
    }
    if let Some(doubt) = working {
        for part in &mut found {
            part.evidence.doubts.push(doubt.clone());
            part.verdict = judge(&part.evidence);
        }
    }
    found
}

fn folder(tree: &Tree, machine: &Machine, places: &[(Place, PathBuf)], id: DirId) -> Candidate {
    let (dir, path) = (tree.dir(id), tree.path(id));
    let mut evidence = Evidence::new(Restore::NotKnown, machine.usage(&path));
    let topic = topic(&path, dir.class(), places);
    if let Some(days) = dir.modified.map(|time| machine.days_since(time))
        && days < RECENT_DAYS
        // Fresh downloads are often needed only once.
        && topic != Some(Topic::Downloads)
    {
        evidence.doubts.push(Doubt::ChangedRecently { days });
    }
    let name = dir.name.to_string_lossy().into_owned();
    Candidate {
        topic,
        ..Candidate::in_tree(Kind::Personal, name, tree, id, evidence)
    }
}

/// The installed program whose name starts the name of this installer: `Pi Roam` for
/// `Pi-Roam-2026.dmg`.
fn installed_from(path: &Path, machine: &Machine) -> Option<String> {
    let kind = path.extension()?.to_string_lossy().to_lowercase();
    if !["dmg", "pkg", "msi", "deb", "rpm"].contains(&kind.as_str()) {
        return None;
    }
    let file = normalise(&path.file_stem()?.to_string_lossy());
    machine
        .apps
        .iter()
        // Short names start too many others.
        .filter(|app| {
            let name = normalise(&app.name);
            name.len() >= 4 && file.starts_with(&name)
        })
        .max_by_key(|app| app.name.len())
        .map(|app| app.name.clone())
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
