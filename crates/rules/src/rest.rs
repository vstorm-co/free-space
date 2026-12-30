//! Everything the other detectors left, so that the whole disk is accounted for.

use std::path::Path;

use freespace_scan::{DirId, Tree};
use freespace_verdict::{Doubt, Evidence, Hold, Restore, Usage};

use crate::{
    Candidate, Kind, Location, Machine, Topic,
    places::{self, Place},
};

const SMALLEST: u64 = 50_000_000;

/// Folders whose every child belongs to one program.
const SHARED: [&str; 10] = [
    "Library/Application Support",
    "Library/Containers",
    "Library/Group Containers",
    ".local/share",
    ".cache",
    ".var/app",
    "snap",
    "AppData/Local",
    "AppData/LocalLow",
    "AppData/Roaming",
];

/// Data of programs that are installed. Programs should clean it by themselves.
pub(crate) fn app_data(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let children = |path: &str| {
        tree.find(&machine.home.join(path))
            .map_or(&[][..], |id| tree.children(id))
    };
    let hidden = children("")
        .iter()
        .filter(|id| tree.dir(**id).name.to_string_lossy().starts_with('.'));
    SHARED
        .into_iter()
        .flat_map(children)
        .chain(hidden)
        .filter(|id| tree.dir(**id).allocated >= SMALLEST)
        .map(|id| {
            let program = owner(&tree.dir(*id).name.to_string_lossy(), machine);
            let hold = Hold::BelongsToProgram {
                program: program.clone(),
            };
            keep(Kind::AppData, program, tree, *id, hold)
        })
        .collect()
}

/// Caches of programs without a rule of their own. The system says that everything in
/// this folder can be rebuilt, but some programs do not follow that.
pub(crate) fn caches(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    caches_in(tree, machine, &machine.home.join("Library/Caches"))
}

pub(crate) fn caches_in(tree: &Tree, machine: &Machine, folder: &Path) -> Vec<Candidate> {
    tree.find(folder)
        .map_or(&[][..], |id| tree.children(id))
        .iter()
        .filter(|id| tree.dir(**id).allocated >= SMALLEST)
        .map(|id| cache(tree, machine, *id))
        .collect()
}

/// The same for one folder, when it is in a place for caches.
pub(crate) fn inspect_cache(tree: &Tree, machine: &Machine, id: DirId) -> Option<Candidate> {
    let path = tree.path(id);
    let is_cache = path.parent() == Some(&machine.home.join("Library/Caches"))
        || (machine.scratch.caches.is_some() && path.parent() == machine.scratch.caches.as_deref());
    is_cache.then(|| cache(tree, machine, id))
}

fn cache(tree: &Tree, machine: &Machine, id: DirId) -> Candidate {
    let path = tree.path(id);
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let mut evidence = Evidence::new(Restore::Automatic, machine.usage(&path));
    if name.starts_with("com.apple.") {
        evidence.holds.push(Hold::PartOfSystem);
    } else {
        evidence.doubts.push(Doubt::Costly {
            reason: "usually comes back on its own, but this program is not known".into(),
        });
    }
    Candidate {
        topic: Some(Topic::Caches),
        ..Candidate::in_tree(Kind::Known, owner(&name, machine), tree, id, evidence)
    }
}

/// Leftovers of the user's places and of the parts of the system.
/// Inner places come first, because outer ones do not count them again.
pub(crate) fn places(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let own = places::of(&machine.home)
        .into_iter()
        .map(|(place, folder)| {
            let name = match place {
                Place::Desktop => "Small files on the Desktop",
                Place::Documents => "Small files in Documents",
                Place::Downloads => "Small downloads",
                Place::Movies => "Small files in Movies",
                Place::Music => "Small files in Music",
                Place::Pictures => "Small files in Pictures",
            };
            (folder, name)
        });
    let in_home = own
        .chain([
            (machine.home.join("Library"), "Small program data"),
            (machine.home.join("AppData"), "Small program data"),
            (machine.home.clone(), "Small files in the home folder"),
        ])
        .map(|(path, name)| (path, name, Hold::ManySmallPieces));
    let brew = Hold::BelongsToProgram {
        program: "Homebrew".into(),
    };
    let outside = [
        ("/opt/homebrew", "Homebrew programs", brew),
        (
            "/Users",
            "Other accounts and shared files",
            Hold::PartOfSystem,
        ),
        ("/Applications", "Smaller programs", Hold::ManySmallPieces),
        ("/opt", "Additional software", Hold::PartOfSystem),
        ("/Library", "System add-ons and tools", Hold::PartOfSystem),
        ("/private", "System working files", Hold::PartOfSystem),
    ]
    .map(|(path, name, hold)| (Path::new(path).to_path_buf(), name, hold));
    in_home
        .chain(outside)
        .filter_map(|(path, name, hold)| {
            let id = tree.find(&path)?;
            Some(keep(Kind::System, name.into(), tree, id, hold))
        })
        .collect()
}

/// The part of the used space that nothing above explains: the system itself, snapshots,
/// and folders that this program may not open.
pub(crate) fn unexplained(candidates: &[Candidate], used: u64, full_access: bool) -> Candidate {
    let mut evidence = Evidence::new(Restore::NotKnown, Usage::NotChecked);
    evidence.holds.push(Hold::PartOfSystem);
    Candidate {
        allocated: used.saturating_sub(candidates.iter().map(|c| c.allocated).sum()),
        ..Candidate::new(
            Kind::System,
            if full_access {
                "macOS"
            } else {
                "macOS and data without access"
            }
            .into(),
            Location::Path("/System".into()),
            evidence,
        )
    }
}

fn keep(kind: Kind, name: String, tree: &Tree, id: DirId, hold: Hold) -> Candidate {
    // Something in so big a folder is nearly always open, so asking tells the user nothing.
    let mut evidence = Evidence::new(Restore::NotKnown, Usage::NotChecked);
    evidence.holds.push(hold);
    Candidate::in_tree(kind, name, tree, id, evidence)
}

/// `Microsoft Teams` for a folder named `com.microsoft.teams2`.
pub(crate) fn owner(folder: &str, machine: &Machine) -> String {
    machine
        .apps
        .iter()
        .find(|app| {
            app.id
                .as_deref()
                .is_some_and(|id| id.eq_ignore_ascii_case(folder) || folder.ends_with(id))
        })
        .map_or_else(|| folder.to_owned(), |app| app.name.clone())
}
