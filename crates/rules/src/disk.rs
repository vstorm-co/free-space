//! Which part of the computer a scan covers: the disk that holds the home folder.

use std::{
    io,
    path::{Path, PathBuf},
};

use freespace_scan::space;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// Where the scan starts.
    pub root: PathBuf,
    pub used: u64,
    /// Folders that show the same files again, other disks, and the system itself.
    pub exclude: Vec<PathBuf>,
    /// Parts of the same disk that look like other ones.
    pub volumes: Vec<PathBuf>,
    /// The system, when it is on this disk.
    pub system: Option<PathBuf>,
}

impl Disk {
    /// `None` for a home folder in an unusual place, such as in a test. That one is
    /// looked at alone.
    pub(crate) fn of(home: &Path) -> io::Result<Option<Self>> {
        if !is_main_home(home) {
            return Ok(None);
        }
        let Some(mut disk) = around(home) else {
            return Ok(None);
        };
        disk.used = space(&disk.root).map(|s| s.total - s.free)?;
        Ok(Some(disk))
    }
}

#[cfg(target_os = "macos")]
fn is_main_home(home: &Path) -> bool {
    home.parent() == Some(Path::new("/Users"))
}

#[cfg(target_os = "linux")]
fn is_main_home(home: &Path) -> bool {
    home == Path::new("/root")
        || ["/home", "/var/home"]
            .iter()
            .any(|homes| home.parent() == Some(Path::new(homes)))
}

/// `Users` directly on any drive.
#[cfg(windows)]
fn is_main_home(home: &Path) -> bool {
    home.parent().is_some_and(|homes| {
        homes.file_name().is_some_and(|name| name == "Users")
            && homes.parent().is_some_and(|drive| drive.parent().is_none())
    })
}

#[cfg(target_os = "macos")]
#[allow(clippy::unnecessary_wraps)] // Other systems may not know.
fn around(_home: &Path) -> Option<Disk> {
    Some(Disk {
        root: "/".into(),
        used: 0,
        // The first holds the same files again, the rest are other disks and devices.
        exclude: ["/System", "/Volumes", "/dev"].map(PathBuf::from).into(),
        volumes: vec![],
        system: Some("/System".into()),
    })
}

#[cfg(target_os = "linux")]
fn around(home: &Path) -> Option<Disk> {
    crate::proc::disk_around(home)
}

/// The folder of Windows is left out: most of its files have two names there, so it would
/// be counted twice, and nothing in it may go.
#[cfg(windows)]
fn around(home: &Path) -> Option<Disk> {
    let root = home.ancestors().last()?.to_path_buf();
    let system = std::env::var_os("SystemRoot")
        .and_then(|path| dunce::canonicalize(path).ok())
        .filter(|path| path.starts_with(&root));
    Some(Disk {
        root,
        used: 0,
        exclude: system.iter().cloned().collect(),
        volumes: vec![],
        system,
    })
}
