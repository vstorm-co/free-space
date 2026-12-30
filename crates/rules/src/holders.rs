//! Windows has no list of open files that an ordinary program may read in full. It does
//! answer, for one file at a time, which processes use it: also for files of programs with
//! more rights, running programs, libraries and files mapped into memory.

use std::{
    ffi::OsString,
    fs, io,
    num::NonZeroUsize,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use freespace_verdict::Usage;
use windows_sys::{
    Wdk::Storage::FileSystem::{FileProcessIdsUsingFileInformation, NtQueryInformationFile},
    Win32::{
        Foundation::{CloseHandle, STATUS_INFO_LENGTH_MISMATCH, STATUS_SUCCESS},
        Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        },
        System::{
            IO::IO_STATUS_BLOCK,
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                QueryFullProcessImageNameW,
            },
        },
    },
};

/// Files per step, small enough to notice an answer or the end of the time.
const STEP: usize = 64;
/// Virus scanners and the search index open files for a moment.
const TRIES: u32 = 4;
const PAUSE: Duration = Duration::from_millis(250);

/// Who uses `root` or anything below it. An answer that is not complete by `deadline`, or
/// that misses a single file, is no answer.
pub(crate) fn usage(root: &Path, deadline: Instant) -> Usage {
    let shared = Shared {
        state: Mutex::new(State {
            todo: vec![Task::Folder(root.to_path_buf())],
            busy: 0,
            end: None,
        }),
        changed: Condvar::new(),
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
            look(task, &mut found)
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

fn look(task: Task, found: &mut Vec<Task>) -> Result<(), End> {
    match task {
        Task::Files(files) => files.iter().try_for_each(|file| ask(file)),
        Task::Folder(folder) => {
            ask(&folder)?;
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
