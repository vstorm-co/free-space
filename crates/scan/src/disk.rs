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
/// Fails when `path` does not exist.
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

#[cfg(windows)]
pub fn space(path: &Path) -> io::Result<Space> {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let path = wide(path);
    let (mut free, mut total) = (0, 0);
    // SAFETY: `path` ends with NUL, both numbers are writable, and the last one may be left out.
    let done = unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &raw mut free,
            &raw mut total,
            std::ptr::null_mut(),
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Space { total, free })
}

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Whether a scan of `path` can tell which space is shared with other files.
#[cfg(target_os = "macos")]
pub fn knows_shared_space(_path: &Path) -> bool {
    true
}

/// Btrfs, XFS and others let files share blocks, and a listing does not show it. Only
/// file systems known to share nothing but hard links count.
#[cfg(target_os = "linux")]
pub fn knows_shared_space(path: &Path) -> bool {
    use std::{ffi::CString, mem::MaybeUninit, os::unix::ffi::OsStrExt};

    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let mut stat = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: `path` is NUL-terminated and `stat` is writable for one `statfs`.
    if unsafe { libc::statfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return false;
    }
    // SAFETY: `statfs` succeeded, so it filled the whole struct.
    let kind = unsafe { stat.assume_init() }.f_type;
    // The first one also stands for ext2 and ext3.
    kind == libc::EXT4_SUPER_MAGIC || kind == libc::TMPFS_MAGIC
}

/// NTFS shares nothing but hard links. ReFS lets files share blocks.
#[cfg(windows)]
pub fn knows_shared_space(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{GetVolumeInformationW, GetVolumePathNameW};

    let path = wide(path);
    // The root of a disk mounted in a folder may be longer than a letter.
    let mut root = [0_u16; 1024];
    let mut system = [0_u16; 16];
    // SAFETY: `path` ends with NUL, and both buffers are writable for the sizes passed. The
    // first call ends `root` with NUL before the second one reads it.
    let done = unsafe {
        GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) != 0
            && GetVolumeInformationW(
                root.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                system.as_mut_ptr(),
                system.len() as u32,
            ) != 0
    };
    done && String::from_utf16_lossy(&system).trim_end_matches('\0') == "NTFS"
}

/// Whether a snapshot may hold on to files deleted from the volume with `path`. True also
/// when nobody can tell.
#[cfg(target_os = "macos")]
pub(crate) fn has_snapshots(path: &Path) -> bool {
    use std::{
        ffi::CString,
        mem::MaybeUninit,
        os::{fd::AsRawFd, unix::ffi::OsStrExt},
    };

    unsafe extern "C" {
        // From <sys/snapshot.h>, missing in `libc`.
        fn fs_snapshot_list(
            dir: libc::c_int,
            wanted: *mut libc::attrlist,
            buffer: *mut libc::c_void,
            size: libc::size_t,
            flags: u32,
        ) -> libc::c_int;
    }
    /// `ATTR_BULK_REQUIRED` from <sys/attr.h>: the name and the returned set.
    const REQUIRED: u32 = 0x8000_0001;

    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    let mut stat = MaybeUninit::<libc::statfs>::uninit();
    // SAFETY: `path` is NUL-terminated and `stat` is writable for one `statfs`.
    if unsafe { libc::statfs(path.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return true;
    }
    // SAFETY: `statfs` succeeded, so it filled the whole struct.
    let stat = unsafe { stat.assume_init() };
    // SAFETY: the kernel ends the name with NUL.
    let mount = unsafe { std::ffi::CStr::from_ptr(stat.f_mntonname.as_ptr()) };
    let mount = match mount.to_bytes() {
        // The system itself is a snapshot. What the user can change is on this volume.
        b"/" => Path::new("/System/Volumes/Data"),
        other => Path::new(std::ffi::OsStr::from_bytes(other)),
    };
    let Ok(dir) = std::fs::File::open(mount) else {
        return true;
    };
    let mut wanted = libc::attrlist {
        bitmapcount: 5,
        reserved: 0,
        commonattr: REQUIRED,
        volattr: 0,
        dirattr: 0,
        fileattr: 0,
        forkattr: 0,
    };
    let mut buffer = [0_u64; 256];
    // SAFETY: the buffer is writable for the size passed, and all pointers outlive the call.
    let count = unsafe {
        fs_snapshot_list(
            dir.as_raw_fd(),
            &raw mut wanted,
            buffer.as_mut_ptr().cast(),
            size_of_val(&buffer),
            0,
        )
    };
    count != 0
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn has_snapshots(_path: &Path) -> bool {
    true
}
