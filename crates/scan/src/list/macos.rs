//! `getattrlistbulk`: names and sizes of a whole directory in a few system calls.
//! Measured about 40% faster than `readdir` + `lstat` on a 980k-entry tree.

use std::{
    ffi::{CString, OsStr},
    io,
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    path::Path,
};

use super::{Entry, Kind, Measure};

const BUFFER_WORDS: usize = 16 * 1024;

// Values from <sys/attr.h> and <sys/stat.h>.
const COMMON_RETURNED: u32 = 0x8000_0000;
const COMMON_ERROR: u32 = 0x2000_0000;
const COMMON_NAME: u32 = 0x1;
const COMMON_DEVICE: u32 = 0x2;
const COMMON_TYPE: u32 = 0x8;
const COMMON_MODIFIED: u32 = 0x400;
const COMMON_FLAGS: u32 = 0x4_0000;
const COMMON_INODE: u32 = 0x200_0000;
const FILE_LINKS: u32 = 0x1;
const FILE_ALLOCATED: u32 = 0x4;
const EXTENDED_PRIVATE_SIZE: u32 = 0x8;
const EXTENDED_FLAGS: u32 = 0x200;
const MAY_SHARE_BLOCKS: u64 = 0x1;
const SHARES_ALL_BLOCKS: u64 = 0x40;
const OPTION_EXTENDED: u64 = 0x20;
const TYPE_DIR: u32 = 2;
const FLAG_DATALESS: u32 = 0x4000_0000;

pub(crate) fn list(
    dir: &Path,
    measure: Measure,
    buffer: &mut Vec<u64>,
    out: &mut Vec<Entry>,
) -> io::Result<()> {
    let extended = match measure {
        Measure::No => 0,
        Measure::ByFlags => EXTENDED_FLAGS,
        Measure::Exactly => EXTENDED_PRIVATE_SIZE,
    };
    if read(dir, extended, buffer, out)? || measure != Measure::ByFlags {
        return Ok(());
    }
    // A clone changed later shares only a part, and only the slow question tells how much.
    out.clear();
    read(dir, EXTENDED_PRIVATE_SIZE, buffer, out).map(drop)
}

/// Tells whether the sizes in [`Entry::exclusive`] are settled.
fn read(
    dir: &Path,
    extended: u32,
    buffer: &mut Vec<u64>,
    out: &mut Vec<Entry>,
) -> io::Result<bool> {
    buffer.resize(BUFFER_WORDS, 0);
    let path = CString::new(dir.as_os_str().as_bytes())?;
    // SAFETY: `path` is a valid NUL-terminated string.
    let fd = unsafe {
        libc::open(
            path.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | libc::O_NOFOLLOW,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` was just opened and has no other owner.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mut wanted = libc::attrlist {
        bitmapcount: 5,
        reserved: 0,
        commonattr: COMMON_RETURNED
            | COMMON_ERROR
            | COMMON_NAME
            | COMMON_DEVICE
            | COMMON_TYPE
            | COMMON_MODIFIED
            | COMMON_FLAGS
            | COMMON_INODE,
        volattr: 0,
        dirattr: 0,
        fileattr: FILE_LINKS | FILE_ALLOCATED,
        // Asking for the private size doubles the time of a listing.
        forkattr: extended,
    };
    let mut settled = true;
    loop {
        // SAFETY: the buffer is writable for the length passed, and `wanted` outlives the call.
        let count = unsafe {
            libc::getattrlistbulk(
                fd.as_raw_fd(),
                (&raw mut wanted).cast(),
                buffer.as_mut_ptr().cast(),
                buffer.len() * 8,
                OPTION_EXTENDED,
            )
        };
        match count {
            0 => return Ok(settled),
            n if n < 0 => return Err(io::Error::last_os_error()),
            n => {
                // SAFETY: the same initialised allocation, viewed as bytes.
                let bytes = unsafe {
                    std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), buffer.len() * 8)
                };
                settled &= parse(bytes, n as usize, out)?;
            }
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let end = self.at + N;
        let value = self.bytes.get(self.at..end).and_then(|s| s.try_into().ok());
        self.at = end;
        value.ok_or_else(malformed)
    }
    fn u32(&mut self) -> io::Result<u32> {
        self.take().map(u32::from_ne_bytes)
    }
    fn u64(&mut self) -> io::Result<u64> {
        self.take().map(u64::from_ne_bytes)
    }
}

fn malformed() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "malformed getattrlistbulk record",
    )
}

/// Attributes come in bit order, except the error, which directly follows the returned set.
/// Tells whether the flags, if asked for, settled what every file shares.
fn parse(bytes: &[u8], count: usize, out: &mut Vec<Entry>) -> io::Result<bool> {
    let mut start = 0;
    let mut settled = true;
    for _ in 0..count {
        let mut r = Reader { bytes, at: start };
        let length = r.u32()? as usize;
        let common = r.u32()?;
        let (_volume, _dir) = (r.u32()?, r.u32()?);
        let file = r.u32()?;
        let extended = r.u32()?;
        let error = if common & COMMON_ERROR != 0 {
            r.u32()?
        } else {
            0
        };
        if error != 0 {
            return Err(io::Error::from_raw_os_error(error as i32));
        }
        if common & COMMON_NAME == 0 {
            return Err(malformed());
        }
        let name_base = r.at;
        let offset = r.u32()? as i32;
        let name_length = r.u32()? as usize;
        let name = name_base
            .checked_add_signed(offset as isize)
            .and_then(|from| bytes.get(from..from + name_length.saturating_sub(1)))
            .ok_or_else(malformed)?;

        let device = if common & COMMON_DEVICE != 0 {
            Some(u64::from(r.u32()?))
        } else {
            None
        };
        let kind = if common & COMMON_TYPE != 0 {
            r.u32()?
        } else {
            0
        };
        let modified = if common & COMMON_MODIFIED != 0 {
            let seconds = r.u64()? as i64;
            r.u64()?;
            seconds
        } else {
            0
        };
        let flags = if common & COMMON_FLAGS != 0 {
            r.u32()?
        } else {
            0
        };
        let inode = if common & COMMON_INODE != 0 {
            r.u64()?
        } else {
            0
        };
        let links = if file & FILE_LINKS != 0 { r.u32()? } else { 1 };
        let allocated = if file & FILE_ALLOCATED != 0 {
            r.u64()?
        } else {
            0
        };
        let private = if extended & EXTENDED_PRIVATE_SIZE != 0 {
            r.u64()?
        } else if extended & EXTENDED_FLAGS != 0 {
            match r.u64()? {
                flags if flags & SHARES_ALL_BLOCKS != 0 => 0,
                flags if flags & MAY_SHARE_BLOCKS == 0 => allocated,
                _ => {
                    settled &= kind == TYPE_DIR || links > 1;
                    0
                }
            }
        } else {
            0
        };

        let is_dir = kind == TYPE_DIR;
        let shared = !is_dir && links > 1;
        out.push(Entry {
            name: OsStr::from_bytes(name).to_os_string(),
            kind: match (is_dir, flags & FLAG_DATALESS != 0) {
                (true, true) => Kind::CloudDir,
                (true, false) => Kind::Dir,
                (false, _) => Kind::Other,
            },
            allocated,
            exclusive: if shared { 0 } else { private.min(allocated) },
            modified,
            shared_inode: device.filter(|_| shared).map(|d| (d, inode)),
            device,
        });
        start += length;
    }
    Ok(settled)
}
