use std::{fs, io, path::Path, time::UNIX_EPOCH};

use super::{Entry, Kind};

pub(crate) fn list(dir: &Path, out: &mut Vec<Entry>) -> io::Result<()> {
    out.clear();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            // Removed between listing and reading: it takes no space any more.
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let (allocated, device, shared_inode) = size_and_identity(&meta);
        out.push(Entry {
            name: entry.file_name(),
            kind: if meta.is_dir() {
                Kind::Dir
            } else {
                Kind::Other
            },
            allocated: if meta.is_dir() { 0 } else { allocated },
            exclusive: if meta.is_dir() || shared_inode.is_some() {
                0
            } else {
                allocated
            },
            modified: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64),
            shared_inode,
            device,
        });
    }
    Ok(())
}

#[cfg(unix)]
fn size_and_identity(meta: &fs::Metadata) -> (u64, Option<u64>, Option<(u64, u64)>) {
    use std::os::unix::fs::MetadataExt;
    let shared = (!meta.is_dir() && meta.nlink() > 1).then(|| (meta.dev(), meta.ino()));
    (meta.blocks() * 512, Some(meta.dev()), shared)
}

/// The standard library reports neither allocated size nor link count on Windows. Used
/// there only for disks without the better listing.
#[cfg(not(unix))]
fn size_and_identity(meta: &fs::Metadata) -> (u64, Option<u64>, Option<(u64, u64)>) {
    (meta.len(), None, None)
}
