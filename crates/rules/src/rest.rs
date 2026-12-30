//! Everything the other detectors left, so that the whole disk is accounted for.

use std::path::{Path, PathBuf};

use freespace_scan::{DirId, Tree};
use freespace_verdict::{Doubt, Evidence, Hold, Restore, Usage};

use crate::{
    Candidate, Disk, Kind, Location, Machine, Topic,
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
    in_home
        .chain(outside(tree))
        .filter_map(|(path, name, hold)| {
            let id = tree.find(&path)?;
            Some(keep(Kind::System, name.into(), tree, id, hold))
        })
        .chain(others(tree))
        .collect()
}

/// Known folders outside the home folder. Nothing in them is ever offered.
fn outside(tree: &Tree) -> Vec<(PathBuf, &'static str, Hold)> {
    let brew = Hold::BelongsToProgram {
        program: "Homebrew".into(),
    };
    let accounts = "Other accounts and shared files";
    let folders = if cfg!(target_os = "macos") {
        vec![
            ("/opt/homebrew", "Homebrew programs", brew),
            ("/Users", accounts, Hold::PartOfSystem),
            ("/Applications", "Smaller programs", Hold::ManySmallPieces),
            ("/opt", "Additional software", Hold::PartOfSystem),
            ("/Library", "System add-ons and tools", Hold::PartOfSystem),
            ("/private", "System working files", Hold::PartOfSystem),
        ]
    } else if cfg!(windows) {
        vec![
            ("Users", accounts, Hold::PartOfSystem),
            ("Program Files", "Installed programs", Hold::PartOfSystem),
            (
                "Program Files (x86)",
                "Installed programs (32-bit)",
                Hold::PartOfSystem,
            ),
            ("ProgramData", "Shared data of programs", Hold::PartOfSystem),
            ("$Recycle.Bin", "Recycle Bin", Hold::OutsideHome),
            (
                "Windows.old",
                "Previous version of Windows",
                Hold::PartOfSystem,
            ),
        ]
    } else {
        vec![
            ("/home", accounts, Hold::PartOfSystem),
            ("/var/home", accounts, Hold::PartOfSystem),
            ("/root", accounts, Hold::PartOfSystem),
            ("/usr", "Installed programs", Hold::PartOfSystem),
            ("/opt", "Additional software", Hold::PartOfSystem),
            ("/var", "System working files", Hold::PartOfSystem),
        ]
    };
    folders
        .into_iter()
        // On Windows below the drive, elsewhere the paths are whole.
        .map(|(path, name, hold)| (tree.root().join(path), name, hold))
        .collect()
}

/// Folders that somebody made next to those of the system, such as `C:\games` or `/data`.
/// What belongs to the system stays with the rest of it.
fn others(tree: &Tree) -> Vec<Candidate> {
    const SYSTEM: [&str; 18] = [
        "bin",
        "boot",
        "dev",
        "etc",
        "lib",
        "lib32",
        "lib64",
        "proc",
        "run",
        "sbin",
        "sys",
        "tmp",
        "lost+found",
        "Config.Msi",
        "PerfLogs",
        "Recovery",
        "System Volume Information",
        "Windows",
    ];
    let is_whole_disk = tree.root().parent().is_none();
    if cfg!(target_os = "macos") || !is_whole_disk {
        return vec![];
    }
    let root = tree.find(tree.root());
    root.map_or(&[][..], |id| tree.children(id))
        .iter()
        .filter(|id| tree.dir(**id).allocated >= SMALLEST)
        .filter_map(|id| {
            let name = tree.dir(*id).name.to_string_lossy();
            let of_system = name.starts_with('$') || SYSTEM.contains(&name.as_ref());
            (!of_system).then(|| {
                let path = tree.path(*id).to_string_lossy().into_owned();
                keep(Kind::System, path, tree, *id, Hold::OutsideHome)
            })
        })
        .collect()
}

/// The part of the used space that nothing above explains: the system itself, snapshots,
/// and folders that this program may not open.
pub(crate) fn unexplained(candidates: &[Candidate], disk: &Disk, full_access: bool) -> Candidate {
    let mut evidence = Evidence::new(Restore::NotKnown, Usage::NotChecked);
    evidence.holds.push(Hold::PartOfSystem);
    let name = if disk.system.is_none() {
        "Data without access"
    } else if cfg!(windows) {
        "Windows and data without access"
    } else if cfg!(target_os = "linux") {
        "Linux and data without access"
    } else if full_access {
        "macOS"
    } else {
        "macOS and data without access"
    };
    let known = candidates.iter().map(|c| c.allocated).sum();
    let place = disk.system.as_ref().unwrap_or(&disk.root);
    Candidate {
        allocated: disk.used.saturating_sub(known),
        ..Candidate::new(
            Kind::System,
            name.into(),
            Location::Path(place.clone()),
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
