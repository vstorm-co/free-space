//! The Trash of the system. Nothing here may delete: what cannot go there stays.

#[cfg(not(windows))]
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

/// Moves by renaming on the same disk, and fails where that is not possible.
#[cfg(target_os = "linux")]
pub(crate) fn put(path: &Path) -> io::Result<()> {
    use gio::prelude::FileExt;

    gio::File::for_path(path)
        .trash(gio::Cancellable::NONE)
        .map_err(io::Error::other)
}

#[cfg(windows)]
pub(crate) use recycle_bin::put;

#[cfg(windows)]
mod recycle_bin {
    use std::{cell::Cell, io, path::Path, rc::Rc};

    use windows::{
        Win32::{
            Foundation::E_ABORT,
            System::Com::{
                CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            UI::Shell::{
                FOF_ALLOWUNDO, FOF_NO_UI, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
                IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl,
                IShellItem, SHCreateItemFromParsingName, TSF_DELETE_RECYCLE_IF_POSSIBLE,
            },
        },
        core::{HRESULT, HSTRING, PCWSTR, Ref, Result, implement},
    };

    pub(crate) fn put(path: &Path) -> io::Result<()> {
        let _com = Com::start()?;
        let in_bin = Rc::new(Cell::new(false));
        let guard: IFileOperationProgressSink = OnlyRecycle {
            in_bin: Rc::clone(&in_bin),
        }
        .into();
        // SAFETY: COM is ready on this thread until `_com` is dropped, which is after
        // everything made here, and the path outlives the call that reads it.
        unsafe {
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            operation.SetOperationFlags(
                FOF_NO_UI | FOF_ALLOWUNDO | FOFX_EARLYFAILURE | FOFX_RECYCLEONDELETE,
            )?;
            operation.DeleteItem(&item, &guard)?;
            operation.PerformOperations()?;
        }
        // Stopped by the guard, or by a file that a program holds.
        if in_bin.get() {
            Ok(())
        } else {
            Err(io::Error::other("the Recycle Bin did not take it"))
        }
    }

    struct Com;

    impl Com {
        fn start() -> Result<Self> {
            // SAFETY: every success is paired with one `CoUninitialize` on this thread,
            // because the value cannot leave the function that made it.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
            Ok(Self)
        }
    }

    impl Drop for Com {
        fn drop(&mut self) {
            // SAFETY: see `start`.
            unsafe { CoUninitialize() }
        }
    }

    /// Windows deletes for good what the Recycle Bin cannot take: things that are too big,
    /// and disks without one. It says so before it starts, which is the time to stop it.
    #[implement(IFileOperationProgressSink)]
    struct OnlyRecycle {
        in_bin: Rc<Cell<bool>>,
    }

    impl IFileOperationProgressSink_Impl for OnlyRecycle_Impl {
        fn PreDeleteItem(&self, flags: u32, _: Ref<IShellItem>) -> Result<()> {
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                return Err(E_ABORT.into());
            }
            Ok(())
        }

        fn PostDeleteItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            result: HRESULT,
            created: Ref<IShellItem>,
        ) -> Result<()> {
            self.in_bin.set(result.is_ok() && created.is_some());
            Ok(())
        }

        fn StartOperations(&self) -> Result<()> {
            Ok(())
        }
        fn FinishOperations(&self, _: HRESULT) -> Result<()> {
            Ok(())
        }
        fn PreRenameItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn PostRenameItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Ok(())
        }
        fn PostMoveItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
        ) -> Result<()> {
            Ok(())
        }
        fn PostCopyItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn PreNewItem(&self, _: u32, _: Ref<IShellItem>, _: &PCWSTR) -> Result<()> {
            Ok(())
        }
        fn PostNewItem(
            &self,
            _: u32,
            _: Ref<IShellItem>,
            _: &PCWSTR,
            _: &PCWSTR,
            _: u32,
            _: HRESULT,
            _: Ref<IShellItem>,
        ) -> Result<()> {
            Ok(())
        }
        fn UpdateProgress(&self, _: u32, _: u32) -> Result<()> {
            Ok(())
        }
        fn ResetTimer(&self) -> Result<()> {
            Ok(())
        }
        fn PauseTimer(&self) -> Result<()> {
            Ok(())
        }
        fn ResumeTimer(&self) -> Result<()> {
            Ok(())
        }
    }
}

/// These use the real Trash, so only CI runs them.
#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, path::PathBuf};

    fn made_up() -> (tempfile::TempDir, [PathBuf; 2]) {
        let home = env::home_dir().unwrap();
        let place = tempfile::tempdir_in(home).unwrap();
        let root = dunce::canonicalize(place.path()).unwrap();
        let (file, folder) = (root.join("free-space-file"), root.join("free-space-folder"));
        fs::create_dir_all(folder.join("deep")).unwrap();
        fs::write(&file, vec![1; 5_000_000]).unwrap();
        fs::write(folder.join("deep/data"), vec![1; 5_000_000]).unwrap();
        (place, [file, folder])
    }

    #[test]
    #[ignore = "puts files in the real Trash"]
    fn files_and_folders_go_to_the_trash() {
        let (_place, paths) = made_up();
        for path in paths {
            put(&path).unwrap();
            assert!(!path.exists());
            #[cfg(target_os = "linux")]
            {
                let bin = env::home_dir().unwrap().join(".local/share/Trash/files");
                assert!(bin.join(path.file_name().unwrap()).exists());
            }
        }
    }

    /// CI first makes the Recycle Bin too small, then turns it off.
    #[cfg(windows)]
    #[test]
    #[ignore = "needs a Recycle Bin that takes nothing"]
    fn what_the_recycle_bin_cannot_take_stays() {
        let (_place, [file, folder]) = made_up();
        let results = [put(&file), put(&folder)];
        assert!(
            file.exists() && folder.join("deep/data").exists(),
            "{results:?}"
        );
        assert!(results.iter().all(Result::is_err), "{results:?}");
    }
}
