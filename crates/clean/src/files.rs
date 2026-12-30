use std::{
    fs, io,
    path::{Component, Path},
    thread,
    time::Duration,
};

use crate::Refusal;

pub(crate) fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// A relative path that cannot lead out of the folder it is joined to.
pub(crate) fn is_inside(relative: &Path) -> bool {
    let mut parts = relative.components().peekable();
    parts.peek().is_some() && parts.all(|c| matches!(c, Component::Normal(_)))
}

/// Creates a folder that only the user can open: saved files may hold keys.
pub(crate) fn private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Moves the whole folder. Windows refuses while a program has anything open in it or works
/// in it, also when it only looks for viruses, so this waits a moment.
pub(crate) fn set_aside(from: &Path, to: &Path) -> Result<(), Refusal> {
    let mut tries = 5;
    loop {
        tries -= 1;
        match fs::rename(from, to) {
            Err(e) if is_held(&e) && tries > 0 => thread::sleep(Duration::from_millis(300)),
            Err(e) if is_held(&e) => return Err(Refusal::UsedMeanwhile),
            result => return Ok(result?),
        }
    }
}

/// `ERROR_ACCESS_DENIED` for something inside, `ERROR_SHARING_VIOLATION` for the folder.
fn is_held(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32))
}

/// Moves `relative` between two folders on the same disk. Never overwrites.
pub(crate) fn move_into(from: &Path, to: &Path, relative: &Path) -> io::Result<()> {
    let target = to.join(relative);
    if exists(&target) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::rename(from.join(relative), target)
}

/// Deletes a folder without following symbolic links.
pub(crate) fn delete(dir: &Path) -> io::Result<()> {
    match fs::remove_dir_all(dir) {
        // Go and others write-protect the folders of their caches.
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {
            unlock_dirs(dir)?;
            fs::remove_dir_all(dir)
        }
        result => result,
    }
}

/// Deletes a folder that holds nothing but folders. Fails when it finds a file.
pub(crate) fn delete_empty(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            delete_empty(&entry.path())?;
        }
    }
    fs::remove_dir(dir)
}

#[cfg(unix)]
fn unlock_dirs(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            unlock_dirs(&entry.path())?;
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn unlock_dirs(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_that_leave_the_folder_are_rejected() {
        assert!(is_inside(Path::new("backend/media/")));
        for bad in ["", "/etc", "../x", "a/../../b"] {
            assert!(!is_inside(Path::new(bad)), "{bad}");
        }
    }
}
