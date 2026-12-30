//! Caches of Chromium, which also lives inside programs such as Slack and Obsidian. Each
//! keeps them among its own data, where they look like something only it may touch.

use std::path::{Path, PathBuf};

use freespace_scan::{DirId, Tree};
use freespace_verdict::{Evidence, Restore, Usage};

use crate::{Candidate, Kind, Machine, Topic, rest};

const SMALLEST: u64 = 50_000_000;

/// Folders whose every child belongs to one program.
const DATA: [&str; 4] = [
    "Library/Application Support",
    "Library/Caches",
    ".config",
    ".cache",
];

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    DATA.iter()
        .filter_map(|data| tree.find(&machine.home.join(data)))
        .flat_map(|data| tree.children(data))
        .flat_map(|program| caches_below(tree, *program))
        .filter_map(|id| inspect(tree, machine, id))
        .collect()
}

fn caches_below(tree: &Tree, id: DirId) -> Vec<DirId> {
    let mut found = vec![];
    let mut todo = vec![id];
    while let Some(id) = todo.pop() {
        for child in tree.children(id) {
            if tree.dir(*child).allocated < SMALLEST {
                continue;
            }
            if is_cache(&tree.path(*child)) {
                found.push(*child);
            } else {
                todo.push(*child);
            }
        }
    }
    found
}

/// `None` for anything that is not such a cache of a program.
pub(crate) fn inspect(tree: &Tree, machine: &Machine, id: DirId) -> Option<Candidate> {
    let path = tree.path(id);
    // On Windows open files cannot tell whether the program itself runs.
    if cfg!(windows) || !is_cache(&path) {
        return None;
    }
    let program = program_of(&path, &machine.home)?;
    // A running program does not keep every file of its cache open.
    let usage = DATA
        .iter()
        .map(|data| machine.usage(&machine.home.join(data).join(&program)))
        .fold(Usage::Idle, both);
    let owner = rest::owner(&program.to_string_lossy(), machine);
    let name = format!("{owner}: {}", tree.dir(id).name.to_string_lossy());
    Some(Candidate {
        topic: Some(Topic::Caches),
        ..Candidate::in_tree(
            Kind::Known,
            name,
            tree,
            id,
            Evidence::new(Restore::Automatic, usage),
        )
    })
}

/// Told by what is inside, because `Cache` alone may be anything.
fn is_cache(path: &Path) -> bool {
    let inside = match path.file_name().and_then(|n| n.to_str()) {
        Some("Cache" | "Cache.noindex") => "Cache_Data/index",
        Some("Code Cache") => "js/index",
        _ => return false,
    };
    path.join(inside).is_file()
}

fn program_of(path: &Path, home: &Path) -> Option<PathBuf> {
    DATA.iter().find_map(|data| {
        let inside = path.strip_prefix(home.join(data)).ok()?;
        let program = inside.components().next()?;
        // The cache itself is not a program.
        (inside.components().count() > 1).then(|| PathBuf::from(program.as_os_str()))
    })
}

fn both(one: Usage, other: Usage) -> Usage {
    match (one, other) {
        (Usage::NotChecked, _) | (_, Usage::NotChecked) => Usage::NotChecked,
        (Usage::InUse { mut by }, Usage::InUse { by: more }) => {
            by.extend(more);
            by.sort();
            by.dedup();
            Usage::InUse { by }
        }
        (Usage::Idle, usage) | (usage, Usage::Idle) => usage,
    }
}
