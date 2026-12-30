//! The Trash of the system.

use std::{io, path::Path};

/// The system picks a free name and remembers where the item came from.
#[cfg(target_os = "macos")]
pub(crate) fn put(path: &Path) -> io::Result<()> {
    use objc2::rc::autoreleasepool;
    use objc2_foundation::{NSFileManager, NSString, NSURL};

    let text = path
        .to_str()
        .ok_or_else(|| io::Error::other("path is not UTF-8"))?;
    autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(text));
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|e| io::Error::other(e.localizedDescription().to_string()))
    })
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn put(_path: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
