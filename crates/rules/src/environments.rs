//! Python environments made of links into a cache. They break when the cache goes.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use freespace_scan::{DirId, Markers, Tree};

pub(crate) const LINKED: &str = "Python environments may be linked to it and would stop working";

/// Whether any environment is, or is set to be, made of links into `cache`. What cannot
/// be read counts as linked.
pub(crate) fn may_link_into(tree: &Tree, cache: DirId, home: &Path) -> bool {
    let set = ["UV_LINK_MODE", "UV_PREVIEW", "UV_PREVIEW_FEATURES"]
        .iter()
        .any(|name| env::var_os(name).is_some_and(|v| asks_for_links(&v.to_string_lossy(), name)));
    set || settings(home).any(|file| match fs::read_to_string(file) {
        Ok(text) => text.lines().any(|line| asks_for_links(line, line)),
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }) || tree
        .iter()
        .filter(|(_, dir)| dir.markers.has(Markers::PYVENV))
        .filter(|(id, _)| !tree.up(*id).any(|above| above == cache))
        .any(|(id, _)| is_linked(&tree.path(id)).unwrap_or(true))
}

fn settings(home: &Path) -> impl Iterator<Item = PathBuf> {
    let moved = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    [
        Some(home.join(".config")),
        moved,
        Some(home.join("AppData/Roaming")),
        Some("/etc".into()),
        env::var_os("PROGRAMDATA").map(PathBuf::from),
    ]
    .into_iter()
    .flatten()
    .map(|dir| dir.join("uv/uv.toml"))
}

/// Preview features may move whole environments into the cache.
fn asks_for_links(value: &str, setting: &str) -> bool {
    let setting = setting.trim_start().to_lowercase();
    let value = value.to_lowercase();
    if setting.starts_with('#') {
        return false;
    }
    value.contains("symlink")
        || setting.contains("preview") && !value.contains("false") && !value.trim().is_empty()
}

/// Looks at one file of every installed package.
fn is_linked(environment: &Path) -> io::Result<bool> {
    let mut packages = vec![environment.join("Lib/site-packages")];
    for version in children(&environment.join("lib"))? {
        packages.push(version.join("site-packages"));
    }
    for package in packages {
        for entry in children(&package)? {
            if entry.extension().is_none_or(|e| e != "dist-info") {
                continue;
            }
            for path in [entry.join("METADATA"), entry] {
                match fs::symlink_metadata(&path) {
                    Ok(meta) if meta.is_symlink() => return Ok(true),
                    Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
        }
    }
    Ok(false)
}

fn children(dir: &Path) -> io::Result<Vec<PathBuf>> {
    match fs::read_dir(dir) {
        Ok(entries) => entries.map(|e| e.map(|e| e.path())).collect(),
        // `lib64` and files next to the versions have no packages.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(vec![])
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::asks_for_links;

    #[test]
    fn settings_that_link_environments_are_noticed() {
        for line in [
            "link-mode = \"symlink\"",
            "preview = true",
            "preview-features = [\"x\"]",
        ] {
            assert!(asks_for_links(line, line), "{line}");
        }
        for line in [
            "# link-mode = \"symlink\"",
            "link-mode = \"copy\"",
            "preview = false",
            "",
        ] {
            assert!(!asks_for_links(line, line), "{line}");
        }
        assert!(asks_for_links("1", "UV_PREVIEW"));
    }
}
