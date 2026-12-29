//! Free space of a volume.

use std::{io, path::Path};

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Space {
    pub total: u64,
    /// Available to this user.
    pub free: u64,
}

/// Size and free space of the volume that holds `path`.
///
/// # Errors
/// Fails when `path` does not exist, and always on Windows for now.
#[cfg(unix)]
pub fn space(path: &Path) -> io::Result<Space> {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};

    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: `path` is NUL-terminated and `stat` is writable for one `statvfs`.
    if unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `statvfs` succeeded, so it filled the whole struct.
    let stat = unsafe { stat.assume_init() };
    // The field widths differ between systems.
    #[allow(clippy::unnecessary_cast)]
    let unit = stat.f_frsize as u64;
    #[allow(clippy::useless_conversion)]
    Ok(Space {
        total: u64::from(stat.f_blocks) * unit,
        free: u64::from(stat.f_bavail) * unit,
    })
}

#[cfg(not(unix))]
pub fn space(_path: &Path) -> io::Result<Space> {
    Err(io::ErrorKind::Unsupported.into())
}
