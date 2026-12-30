//! Windows has no list of open files that an ordinary program may read in full. Three
//! questions together give an answer without one, also about programs with more rights:
//!
//! 1. A folder cannot be renamed while anything below it is open or a program works in it.
//!    Asking to rename it to the name it already has changes nothing and is checked the same.
//! 2. That does not cover running programs and loaded libraries. For one file at a time
//!    Windows tells which processes use it. This is slow, so only programs are asked about.
//! 3. A virtual machine that runs may hide what works in a folder.
//!
//! Not covered: a file that is only mapped into memory and closed. A program that has one
//! does not notice when the file is deleted.

use std::{
    ffi::OsString,
    fs,
    io::{self, Read},
    mem::offset_of,
    num::NonZeroUsize,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    ptr,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use freespace_scan::knows_shared_space as is_ntfs;
use freespace_verdict::Usage;
use windows_sys::{
    Wdk::Storage::FileSystem::{FileProcessIdsUsingFileInformation, NtQueryInformationFile},
    Win32::{
        Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, INVALID_HANDLE_VALUE,
            STATUS_INFO_LENGTH_MISMATCH, STATUS_SUCCESS,
        },
        Storage::FileSystem::{
            DELETE, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES, FILE_RENAME_INFO, FileRenameInfo,
            SYNCHRONIZE, SetFileInformationByHandle,
        },
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            IO::IO_STATUS_BLOCK,
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
};

/// How long to look for the name of a program that is known to use the folder.
const NAMING: Duration = Duration::from_secs(10);
/// Files per step, small enough to notice an answer or the end of the time.
const STEP: usize = 64;
/// Virus scanners and the search index open files for a moment.
const TRIES: u32 = 4;
const PAUSE: Duration = Duration::from_millis(250);

/// Whether a virtual machine runs that may work on folders of Windows. Files that programs
/// inside open are seen here as opened by WSL, but the folder in which such a program
/// works is not. True also when nobody can tell.
fn virtual_machine_runs() -> bool {
    // SAFETY: the call takes no pointers.
    let list = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if list == INVALID_HANDLE_VALUE {
        return true;
    }
    let mut process = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut found = false;
    // SAFETY: the handle is open until the end of the block, and `process` is one struct
    // with its size filled in, as the calls require.
    unsafe {
        let mut more = Process32FirstW(list, &raw mut process) != 0;
        // The list always has this program, so an empty one is a failure.
        found |= !more;
        while more {
            let name = String::from_utf16_lossy(&process.szExeFile);
            found |= name.to_ascii_lowercase().starts_with("vmmem");
            more = Process32NextW(list, &raw mut process) != 0;
        }
        CloseHandle(list);
    }
    found
}

/// Who uses `root` or anything below it. What is not complete by `deadline`, or misses a
/// single file, is no answer.
pub(crate) fn usage(root: &Path, deadline: Instant) -> Usage {
    // Other file systems were not tried.
    if virtual_machine_runs() || !is_ntfs(root) {
        return Usage::NotChecked;
    }
    // With letters as they are on the disk, or the rename below would change them.
    let Ok(root) = fs::canonicalize(root) else {
        return Usage::NotChecked;
    };
    match is_free(&root) {
        Ok(true) => search(&root, Which::Programs, deadline),
        // Somebody holds it, and only the name is missing.
        Ok(false) => match search(&root, Which::All, deadline.min(Instant::now() + NAMING)) {
            Usage::InUse { by } => Usage::InUse { by },
            Usage::Idle | Usage::NotChecked => Usage::NotChecked,
        },
        Err(_) => Usage::NotChecked,
    }
}

/// Whether Windows would let the folder move: nothing below it is open.
fn is_free(root: &Path) -> io::Result<bool> {
    // First something is open for sure. If that does not show, this way of asking does not
    // work here.
    if let Some(entry) = fs::read_dir(root)?.next() {
        let _held = fs::OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(entry?.path())?;
        if !is_refused(&keep_name(root))? {
            return Err(io::ErrorKind::Unsupported.into());
        }
    }
    for _ in 1..TRIES {
        if !is_refused(&keep_name(root))? {
            return Ok(true);
        }
        thread::sleep(PAUSE);
    }
    Ok(!is_refused(&keep_name(root))?)
}

fn is_refused(result: &io::Result<()>) -> io::Result<bool> {
    match result {
        Ok(()) => Ok(false),
        Err(e) => match e.raw_os_error().map(|code| code as u32) {
            Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION) => Ok(true),
            _ => Err(io::Error::new(e.kind(), e.to_string())),
        },
    }
}

/// Renames a folder to the name it has.
fn keep_name(path: &Path) -> io::Result<()> {
    let folder = fs::OpenOptions::new()
        .access_mode(DELETE | FILE_READ_ATTRIBUTES | SYNCHRONIZE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let name: Vec<u16> = path.as_os_str().encode_wide().collect();
    let size = offset_of!(FILE_RENAME_INFO, FileName) + (name.len() + 1) * 2;
    // Numbers of eight bytes, because the struct needs that alignment. The zero after the
    // name and "do not replace" come from the empty buffer.
    let mut buffer = vec![0_u64; size.max(size_of::<FILE_RENAME_INFO>()).div_ceil(8)];
    let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
    // SAFETY: the buffer is aligned and large enough for the struct with the whole name, and
    // it lives until the call returns. The handle is open.
    let done = unsafe {
        (*info).FileNameLength = (name.len() * 2) as u32;
        ptr::copy_nonoverlapping(
            name.as_ptr(),
            (&raw mut (*info).FileName).cast::<u16>(),
            name.len(),
        );
        SetFileInformationByHandle(
            folder.as_raw_handle(),
            FileRenameInfo,
            info.cast(),
            size_of_val(buffer.as_slice()) as u32,
        )
    };
    if done == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Which {
    Programs,
    All,
}

/// Asks about each file who uses it, and stops at the first one in use.
fn search(root: &Path, which: Which, deadline: Instant) -> Usage {
    let shared = Shared {
        state: Mutex::new(State {
            todo: vec![Task::Folder(root.to_path_buf())],
            busy: 0,
            end: None,
        }),
        changed: Condvar::new(),
        which,
        deadline,
    };
    let workers = thread::available_parallelism().map_or(4, NonZeroUsize::get);
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| work(&shared));
        }
    });
    let state = shared.state.into_inner();
    match state.unwrap_or_else(PoisonError::into_inner).end {
        None => Usage::Idle,
        Some(End::Used(by)) => Usage::InUse { by },
        Some(End::Unknown) => Usage::NotChecked,
    }
}

enum Task {
    Folder(PathBuf),
    Files(Vec<PathBuf>),
}

enum End {
    Used(Vec<String>),
    Unknown,
}

struct State {
    todo: Vec<Task>,
    busy: usize,
    end: Option<End>,
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    which: Which,
    deadline: Instant,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn work(shared: &Shared) {
    while let Some(task) = next(shared) {
        let mut found = vec![];
        // A panic would leave the others waiting, so nothing below may cause one.
        let result = if Instant::now() > shared.deadline {
            Err(End::Unknown)
        } else {
            look(task, shared.which, &mut found)
        };
        let mut state = shared.lock();
        state.busy -= 1;
        state.todo.append(&mut found);
        if let Err(end) = result {
            // A program that uses it says more than a file that could not be asked about.
            if !matches!(state.end, Some(End::Used(_))) {
                state.end = Some(end);
            }
        }
        drop(state);
        shared.changed.notify_all();
    }
}

fn next(shared: &Shared) -> Option<Task> {
    let mut state = shared.lock();
    loop {
        if state.end.is_some() {
            return None;
        }
        if let Some(task) = state.todo.pop() {
            state.busy += 1;
            return Some(task);
        }
        if state.busy == 0 {
            return None;
        }
        state = shared
            .changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner);
    }
}

fn look(task: Task, which: Which, found: &mut Vec<Task>) -> Result<(), End> {
    match task {
        Task::Files(files) => files.iter().try_for_each(|file| {
            if which == Which::All || is_program(file).map_err(|_| End::Unknown)? {
                ask(file)?;
            }
            Ok(())
        }),
        Task::Folder(folder) => {
            if which == Which::All {
                ask(&folder)?;
            }
            let mut files = vec![];
            let entries = match fs::read_dir(&folder) {
                Ok(entries) => entries,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(_) => return Err(End::Unknown),
            };
            for entry in entries {
                let entry = entry.map_err(|_| End::Unknown)?;
                // Links are not folders here, so nothing outside is asked about.
                if entry.file_type().map_err(|_| End::Unknown)?.is_dir() {
                    found.push(Task::Folder(entry.path()));
                } else {
                    files.push(entry.path());
                }
            }
            let steps = files.chunks(STEP).map(|step| Task::Files(step.to_vec()));
            found.extend(steps);
            Ok(())
        }
    }
}

/// Windows runs and loads only files that begin with these letters, whatever their name.
fn is_program(path: &Path) -> io::Result<bool> {
    let mut start = [0; 2];
    let opened = fs::OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(path);
    match opened.and_then(|mut file| file.read_exact(&mut start)) {
        Ok(()) => Ok(start == *b"MZ"),
        // Shorter than that, or gone.
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::UnexpectedEof | io::ErrorKind::NotFound
            ) =>
        {
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

fn ask(path: &Path) -> Result<(), End> {
    let mut tries = 0;
    loop {
        tries += 1;
        match processes(path) {
            Ok(using) if using.is_empty() => return Ok(()),
            // Removed in the meantime, so nobody can use it under this name.
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            _ if tries < TRIES => thread::sleep(PAUSE),
            Err(_) => return Err(End::Unknown),
            Ok(using) => {
                let mut by: Vec<_> = using.into_iter().map(name).collect();
                by.sort();
                by.dedup();
                return Err(End::Used(by));
            }
        }
    }
}

/// Numbers of the processes that use the file or folder, without this one.
fn processes(path: &Path) -> io::Result<Vec<usize>> {
    let file = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    // `FILE_PROCESS_IDS_USING_FILE_INFORMATION`: how many, then the numbers.
    let mut answer = vec![0_usize; 64];
    loop {
        let mut status = IO_STATUS_BLOCK::default();
        // SAFETY: the handle is open, and both buffers are writable for the sizes passed.
        let result = unsafe {
            NtQueryInformationFile(
                file.as_raw_handle(),
                &raw mut status,
                answer.as_mut_ptr().cast(),
                size_of_val(answer.as_slice()) as u32,
                FileProcessIdsUsingFileInformation,
            )
        };
        match result {
            STATUS_SUCCESS => break,
            STATUS_INFO_LENGTH_MISMATCH if answer.len() < 1 << 16 => {
                answer.resize(answer.len() * 4, 0);
            }
            _ => return Err(io::Error::other(format!("status {result:#x}"))),
        }
    }
    // The count takes 32 bits, and the rest of its word is padding.
    let count = answer[0] & 0xFFFF_FFFF;
    let numbers = answer.get(1..=count).ok_or(io::ErrorKind::InvalidData)?;
    let own = std::process::id() as usize;
    Ok(numbers.iter().copied().filter(|n| *n != own).collect())
}

/// `node` for `C:\\Program Files\\nodejs\\node.exe`.
fn name(process: usize) -> String {
    let mut path = [0_u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: the buffer is writable for `length` letters. The handle is checked before use
    // and closed once.
    let known = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process as u32);
        if handle.is_null() {
            false
        } else {
            let done = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                path.as_mut_ptr(),
                &raw mut length,
            );
            CloseHandle(handle);
            done != 0
        }
    };
    let path = PathBuf::from(OsString::from_wide(&path[..length as usize]));
    match path.file_stem() {
        Some(stem) if known => stem.to_string_lossy().into_owned(),
        _ => format!("PID {process}"),
    }
}
