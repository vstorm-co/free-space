//! `FileIdExtdDirectoryInfo` returns names, sizes on disk and kinds of many entries per
//! call. The standard library knows only the length of a file, which is wrong for
//! compressed files and for those kept in the cloud.

use std::{
    ffi::OsString,
    fs, io,
    mem::offset_of,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
    ptr,
};

use windows_sys::Win32::{
    Foundation::{
        ERROR_CALL_NOT_IMPLEMENTED, ERROR_INVALID_FUNCTION, ERROR_INVALID_LEVEL,
        ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, ERROR_NOT_SUPPORTED,
    },
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_OFFLINE,
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_ID_EXTD_DIR_INFO, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FileIdExtdDirectoryInfo,
        GetFileInformationByHandle, GetFileInformationByHandleEx,
    },
};

use super::{Entry, Kind, Measure, portable};

const BUFFER_BYTES: usize = 64 * 1024;
/// Set in tags of links: symbolic links and mount points.
const NAME_SURROGATE: u32 = 0x2000_0000;
/// Folders of cloud programs, whatever the number of the program in the middle.
const CLOUD: u32 = 0x9000_001A;
const CLOUD_PROGRAM: u32 = 0xF000;
/// Seconds between 1601, where Windows starts counting, and 1970.
const TO_UNIX: i64 = 11_644_473_600;

pub(crate) fn list(
    dir: &Path,
    measure: Measure,
    buffer: &mut Vec<u64>,
    out: &mut Vec<Entry>,
) -> io::Result<()> {
    let handle = fs::OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)?;
    buffer.resize(BUFFER_BYTES / 8, 0);
    let mut first = true;
    loop {
        // SAFETY: the handle is open and the buffer is writable for the size passed.
        let done = unsafe {
            GetFileInformationByHandleEx(
                handle.as_raw_handle(),
                FileIdExtdDirectoryInfo,
                buffer.as_mut_ptr().cast(),
                BUFFER_BYTES as u32,
            )
        };
        if done == 0 {
            let error = io::Error::last_os_error();
            return match error.raw_os_error().map(|code| code as u32) {
                Some(ERROR_NO_MORE_FILES) => Ok(()),
                // FAT and some network disks do not have this listing.
                Some(
                    ERROR_INVALID_PARAMETER
                    | ERROR_INVALID_FUNCTION
                    | ERROR_INVALID_LEVEL
                    | ERROR_NOT_SUPPORTED
                    | ERROR_CALL_NOT_IMPLEMENTED,
                ) if first => portable::list(dir, out),
                _ => Err(error),
            };
        }
        first = false;
        parse(dir, measure, buffer, out)?;
    }
}

fn parse(dir: &Path, measure: Measure, buffer: &[u64], out: &mut Vec<Entry>) -> io::Result<()> {
    let malformed = || io::Error::from(io::ErrorKind::InvalidData);
    let size = size_of_val(buffer);
    let mut offset = 0;
    loop {
        if offset + size_of::<FILE_ID_EXTD_DIR_INFO>() > size {
            return Err(malformed());
        }
        // SAFETY: the whole struct lies in the buffer, which holds only initialised numbers,
        // and any bytes make a valid one. The read does not need alignment.
        let info: FILE_ID_EXTD_DIR_INFO =
            unsafe { ptr::read_unaligned(buffer.as_ptr().cast::<u8>().add(offset).cast()) };
        let start = offset + offset_of!(FILE_ID_EXTD_DIR_INFO, FileName);
        let letters = info.FileNameLength as usize / 2;
        if start + letters * 2 > size {
            return Err(malformed());
        }
        let mut name = vec![0_u16; letters];
        // SAFETY: the source was just checked to lie in the buffer, and `name` has room for
        // exactly this many letters.
        unsafe {
            ptr::copy_nonoverlapping(
                buffer.as_ptr().cast::<u8>().add(start),
                name.as_mut_ptr().cast::<u8>(),
                letters * 2,
            );
        }
        let name = OsString::from_wide(&name);
        if name != "." && name != ".." {
            out.push(entry(dir, name, &info, measure));
        }
        if info.NextEntryOffset == 0 {
            return Ok(());
        }
        offset += info.NextEntryOffset as usize;
    }
}

fn entry(dir: &Path, name: OsString, info: &FILE_ID_EXTD_DIR_INFO, measure: Measure) -> Entry {
    let kind = kind(info.FileAttributes, info.ReparsePointTag);
    let allocated = match kind {
        Kind::Other => u64::try_from(info.AllocationSize).unwrap_or(0),
        Kind::Dir | Kind::CloudDir => 0,
    };
    let is_link = info.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0;
    let (mut exclusive, mut shared_inode) = (allocated, None);
    if kind == Kind::Other && !is_link && measure != Measure::No {
        match links(&dir.join(&name)) {
            Ok((1, _)) => {}
            Ok((_, id)) => (exclusive, shared_inode) = (0, Some(id)),
            // Without an answer nothing is certain to come back.
            Err(_) => exclusive = 0,
        }
    }
    Entry {
        name,
        kind,
        allocated,
        exclusive,
        modified: info.LastWriteTime / 10_000_000 - TO_UNIX,
        shared_inode,
        // Other disks are behind mount points, which are not entered.
        device: None,
    }
}

fn kind(attributes: u32, tag: u32) -> Kind {
    const ELSEWHERE: u32 = FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    if attributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Kind::Other;
    }
    if attributes & ELSEWHERE != 0 {
        return Kind::CloudDir;
    }
    if attributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 || tag & !CLOUD_PROGRAM == CLOUD {
        return Kind::Dir;
    }
    if tag & NAME_SURROGATE != 0 {
        return Kind::Other;
    }
    // Something else fills this folder, and listing it could start a download.
    Kind::CloudDir
}

/// How many names the file has, and its `(disk, number)`.
fn links(path: &Path) -> io::Result<(u32, (u64, u64))> {
    let file = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and `info` is writable for one struct.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut info) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let number = u64::from(info.nFileIndexHigh) << 32 | u64::from(info.nFileIndexLow);
    let disk = u64::from(info.dwVolumeSerialNumber);
    Ok((info.nNumberOfLinks, (disk, number)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_and_folders_from_the_cloud_are_not_entered() {
        const DIR: u32 = FILE_ATTRIBUTE_DIRECTORY;
        const LINK: u32 = DIR | FILE_ATTRIBUTE_REPARSE_POINT;
        assert_eq!(kind(DIR, 0), Kind::Dir);
        assert_eq!(kind(LINK, 0xA000_0003), Kind::Other, "mount point");
        assert_eq!(kind(LINK, 0xA000_000C), Kind::Other, "symbolic link");
        assert_eq!(kind(LINK, 0x9000_601A), Kind::Dir, "OneDrive, on this disk");
        assert_eq!(kind(LINK, 0x9000_001C), Kind::CloudDir, "made on demand");
        let away = LINK | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
        assert_eq!(kind(away, 0x9000_601A), Kind::CloudDir);
        assert_eq!(kind(FILE_ATTRIBUTE_OFFLINE, 0), Kind::Other);
    }
}
