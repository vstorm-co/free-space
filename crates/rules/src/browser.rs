//! Caches of Chromium, which also lives inside programs such as Slack and Obsidian. Each
//! keeps them among its own data, where they look like something only it may touch.

use std::path::{Path, PathBuf};

use freespace_scan::{DirId, Tree};
use freespace_verdict::{Evidence, Restore, Usage};

use crate::{Candidate, Kind, Machine, Topic, rest};

const SMALLEST: u64 = 50_000_000;

/// Folders whose every child belongs to one program.
const DATA: [&str; 6] = [
    "Library/Application Support",
    "Library/Caches",
    ".config",
    ".cache",
    "AppData/Local",
    "AppData/Roaming",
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
    if !is_cache(&path) {
        return None;
    }
    if cfg!(windows) {
        // Without the profile nobody can tell whether the program runs.
        let program = program_with(&profile_of(&path, &machine.home)?)?;
        // Answered later, by asking about the whole profile.
        return Some(candidate(tree, id, &program, Usage::NotChecked));
    }
    let program = program_of(&path, &machine.home)?;
    // A running program does not keep every file of its cache open.
    let usage = DATA
        .iter()
        .map(|data| machine.usage(&machine.home.join(data).join(&program)))
        .fold(Usage::Idle, both);
    let owner = rest::owner(&program.to_string_lossy(), machine);
    Some(candidate(tree, id, &owner, usage))
}

fn candidate(tree: &Tree, id: DirId, program: &str, usage: Usage) -> Candidate {
    let name = format!("{program}: {}", tree.dir(id).name.to_string_lossy());
    Candidate {
        topic: Some(Topic::Caches),
        ..Candidate::in_tree(
            Kind::Known,
            name,
            tree,
            id,
            Evidence::new(Restore::Automatic, usage),
        )
    }
}

/// The folder that has to be free before a cache at `path` may go. A program keeps
/// something in its profile open for as long as it runs, but not always in the cache.
/// Used where the system tells who uses a folder only when asked about it.
pub(crate) fn profile_of(path: &Path, home: &Path) -> Option<PathBuf> {
    if !is_cache(path) {
        return None;
    }
    let mut data = DATA.iter().map(|data| home.join(data));
    let data = data.find(|data| path.starts_with(data))?;
    path.ancestors()
        .skip(1)
        .take_while(|folder| *folder != data)
        .find(|folder| folder.join("Local State").is_file())
        .map(Path::to_path_buf)
}

/// `Chrome` for `Google/Chrome/User Data`, and `Slack` for `Slack`.
fn program_with(profile: &Path) -> Option<String> {
    let folder = match profile.file_name()?.to_str() {
        Some("User Data" | "EBWebView") => profile.parent()?,
        _ => profile,
    };
    Some(folder.file_name()?.to_string_lossy().into_owned())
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

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn the_profile_is_the_folder_with_the_state_of_the_program() {
        let home = tempfile::tempdir().unwrap();
        let file = |path: &str| {
            let path = home.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        };
        let found = |path: &str| {
            let profile = profile_of(&home.path().join(path), home.path())?;
            program_with(&profile)
        };
        let chrome = "AppData/Local/Google/Chrome/User Data";
        file(&format!("{chrome}/Local State"));
        file(&format!("{chrome}/Default/Cache/Cache_Data/index"));
        file("AppData/Roaming/Slack/Local State");
        file("AppData/Roaming/Slack/Code Cache/js/index");
        file("AppData/Roaming/Inny/Cache/Cache_Data/index");
        // Not the profile of one program.
        file("AppData/Roaming/Local State");
        assert_eq!(
            found(&format!("{chrome}/Default/Cache")).as_deref(),
            Some("Chrome")
        );
        assert_eq!(
            found("AppData/Roaming/Slack/Code Cache").as_deref(),
            Some("Slack")
        );
        assert_eq!(found("AppData/Roaming/Inny/Cache"), None);
        assert_eq!(found(&format!("{chrome}/Default")), None, "not a cache");
    }
}
