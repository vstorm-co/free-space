//! Everything the other detectors left, so that the whole disk is accounted for.

use std::path::Path;

use freespace_scan::{DirId, Tree};
use freespace_verdict::{Doubt, Evidence, Hold, Restore, Usage};

use crate::{Candidate, Kind, Location, Machine, Topic};

const SMALLEST: u64 = 50_000_000;

/// Folders whose every child belongs to one program.
const SHARED: [&str; 5] = [
    "Library/Application Support",
    "Library/Containers",
    "Library/Group Containers",
    ".local/share",
    ".cache",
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
    tree.find(&machine.home.join("Library/Caches"))
        .map_or(&[][..], |id| tree.children(id))
        .iter()
        .filter(|id| tree.dir(**id).allocated >= SMALLEST)
        .map(|id| {
            let name = tree.dir(*id).name.to_string_lossy();
            let mut evidence = Evidence::new(Restore::Automatic, machine.usage(&tree.path(*id)));
            if name.starts_with("com.apple.") {
                evidence.holds.push(Hold::PartOfSystem);
            } else {
                evidence.doubts.push(Doubt::Costly {
                    reason: "zwykle odtwarza się sam, ale nie znam tego programu".into(),
                });
            }
            Candidate {
                topic: Some(Topic::Caches),
                ..Candidate::in_tree(Kind::Known, owner(&name, machine), tree, *id, evidence)
            }
        })
        .collect()
}

/// Leftovers of the user's places and of the parts of the system.
/// Inner places come first, because outer ones do not count them again.
pub(crate) fn places(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let in_home = [
        ("Desktop", "Drobne pliki na Biurku"),
        ("Documents", "Drobne pliki w Dokumentach"),
        ("Downloads", "Drobne pobrane pliki"),
        ("Movies", "Drobne pliki w Filmach"),
        ("Music", "Drobne pliki w Muzyce"),
        ("Pictures", "Drobne pliki w Obrazach"),
        ("Library", "Drobne dane programów"),
        ("", "Drobne pliki w katalogu domowym"),
    ]
    .map(|(path, name)| (machine.home.join(path), name, Hold::ManySmallPieces));
    let brew = Hold::BelongsToProgram {
        program: "Homebrew".into(),
    };
    let outside = [
        ("/opt/homebrew", "Programy z Homebrew", brew),
        (
            "/Users",
            "Konta innych osób i pliki wspólne",
            Hold::PartOfSystem,
        ),
        ("/Applications", "Mniejsze programy", Hold::ManySmallPieces),
        ("/opt", "Dodatkowe oprogramowanie", Hold::PartOfSystem),
        (
            "/Library",
            "Dodatki i narzędzia systemowe",
            Hold::PartOfSystem,
        ),
        ("/private", "Pliki robocze systemu", Hold::PartOfSystem),
    ]
    .map(|(path, name, hold)| (Path::new(path).to_path_buf(), name, hold));
    in_home
        .into_iter()
        .chain(outside)
        .filter_map(|(path, name, hold)| {
            // `join("")` leaves a slash at the end, which `find` does not mind.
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
                "macOS i dane bez dostępu"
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
fn owner(folder: &str, machine: &Machine) -> String {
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
