//! Lists one directory. Each platform returns the same [`Entry`].

use std::{ffi::OsString, io, path::Path};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(not(target_os = "macos"), test))]
mod portable;
#[cfg(windows)]
mod windows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Dir,
    /// A directory whose content is only in the cloud. Opening it would download it.
    CloudDir,
    /// Regular file, symlink, socket or device. Symlinks are never followed.
    Other,
}

#[derive(Debug, Clone)]
pub(crate) struct Entry {
    pub name: OsString,
    pub kind: Kind,
    /// Space taken on disk, in bytes.
    pub allocated: u64,
    /// Space that deleting this entry alone gives back, when asked for. Lower than
    /// `allocated` for hard links and, on macOS, for APFS clones.
    pub exclusive: u64,
    /// Last write, in seconds since the Unix epoch.
    pub modified: i64,
    /// `(device, inode)` for files that have more than one hard link.
    pub shared_inode: Option<(u64, u64)>,
    pub device: Option<u64>,
}

/// How to find out what a file shares with others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(target_os = "macos", windows)), allow(dead_code))]
pub(crate) enum Measure {
    No,
    /// From flags where they settle it. They say nothing about snapshots of the disk.
    ByFlags,
    Exactly,
}

/// Reusable per-thread memory for directory listings.
#[derive(Default)]
pub(crate) struct Buffer {
    #[cfg(any(target_os = "macos", windows))]
    words: Vec<u64>,
}

pub(crate) fn list(
    dir: &Path,
    measure: Measure,
    buffer: &mut Buffer,
    out: &mut Vec<Entry>,
) -> io::Result<()> {
    out.clear();
    #[cfg(target_os = "macos")]
    {
        macos::list(dir, measure, &mut buffer.words, out)
    }
    #[cfg(windows)]
    {
        windows::list(dir, measure, &mut buffer.words, out)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = (measure, buffer);
        portable::list(dir, out)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn macos_and_portable_listings_agree() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("sub")).unwrap();
        std::os::unix::fs::symlink("/", dir.path().join("link")).unwrap();
        for i in 0..3000 {
            std::fs::write(dir.path().join(format!("plik-ż-{i}")), vec![1; i * 7]).unwrap();
        }
        std::fs::hard_link(dir.path().join("plik-ż-9"), dir.path().join("twardy")).unwrap();

        let key = |e: &Entry| {
            (
                e.name.clone(),
                e.kind == Kind::Dir,
                e.allocated,
                e.modified,
                e.shared_inode,
            )
        };
        let (mut fast, mut slow) = (vec![], vec![]);
        list(
            dir.path(),
            Measure::Exactly,
            &mut Buffer::default(),
            &mut fast,
        )
        .unwrap();
        portable::list(dir.path(), &mut slow).unwrap();
        let mut fast: Vec<_> = fast.iter().map(key).collect();
        let mut slow: Vec<_> = slow.iter().map(key).collect();
        fast.sort();
        slow.sort();
        assert_eq!(fast.len(), 3003);
        assert_eq!(fast, slow);
    }
}
