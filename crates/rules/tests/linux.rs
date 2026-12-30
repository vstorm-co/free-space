//! Real processes, as `/proc` shows them. Needs a whole system: in a container the answer
//! is always "not checked".
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.

use std::{
    fs::{self, File},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, MutexGuard, PoisonError},
};

use freespace_rules::{Catalog, Kind, Machine, analyse, scan_options};
use freespace_scan::scan;
use freespace_verdict::{Hold, Usage, Verdict};

const CACHE: &str = ".cache/uv";

/// One process that cannot be read changes the answer for every folder, so tests take turns.
static TURN: Mutex<()> = Mutex::new(());

struct Home {
    _turn: MutexGuard<'static, ()>,
    _temp: tempfile::TempDir,
    path: PathBuf,
}

impl Home {
    fn with_cache() -> Self {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let temp = tempfile::tempdir().unwrap();
        let path = dunce::canonicalize(temp.path()).unwrap();
        fs::create_dir_all(path.join(CACHE)).unwrap();
        fs::write(path.join(CACHE).join("blob"), vec![1; 12_000_000]).unwrap();
        Self {
            _turn: turn,
            _temp: temp,
            path,
        }
    }

    fn cache(&self) -> PathBuf {
        self.path.join(CACHE)
    }

    fn usage(&self, path: &Path) -> Usage {
        Machine::current(&self.path, false).unwrap().usage(path)
    }

    fn verdict(&self) -> Verdict {
        let machine = Machine::current(&self.path, false).unwrap();
        let tree = scan(&self.path, &scan_options(&self.path)).unwrap();
        let report = analyse(&tree, &machine, &Catalog::built_in().unwrap());
        let found = report.candidates.into_iter();
        found
            .filter(|c| c.kind == Kind::Known)
            .map(|c| c.verdict)
            .next()
            .unwrap()
    }

    /// A copy of the shell. One that may be run but not read is closed to `/proc` as well.
    fn shell(&self, path: &str, mode: u32) -> PathBuf {
        let path = self.path.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy("/bin/sh", &path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
        path
    }
}

/// A program that waits until it is dropped.
struct Running(Child);

impl Running {
    fn start(command: &mut Command) -> Self {
        Self(command.stdin(Stdio::piped()).spawn().unwrap())
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        // This closes the input first, which ends the program and its children.
        let _ = self.0.wait();
    }
}

fn waiting() -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", "read x"]);
    command
}

fn used_by_shell() -> Usage {
    Usage::InUse {
        by: vec!["sh".into()],
    }
}

#[test]
fn an_idle_folder_is_safe() {
    let home = Home::with_cache();
    let _elsewhere = Running::start(waiting().current_dir(&home.path));
    assert_eq!(home.usage(&home.cache()), Usage::Idle);
    assert_eq!(home.verdict(), Verdict::Safe { save_first: vec![] });
}

#[test]
fn an_open_file_holds_its_folder() {
    let home = Home::with_cache();
    let file = File::options()
        .append(true)
        .open(home.cache().join("blob"))
        .unwrap();
    let running = Running::start(waiting().stdout(file));
    assert_eq!(home.usage(&home.cache()), used_by_shell());
    assert_eq!(
        home.verdict(),
        Verdict::Keep {
            holds: vec![Hold::InUse {
                by: vec!["sh".into()]
            }]
        }
    );
    drop(running);
    assert_eq!(home.usage(&home.cache()), Usage::Idle);
}

#[test]
fn a_working_directory_holds_its_folder_also_after_a_rename() {
    let home = Home::with_cache();
    let inside = home.cache().join("deep/er");
    fs::create_dir_all(&inside).unwrap();
    let _running = Running::start(waiting().current_dir(&inside));
    assert_eq!(home.usage(&home.cache()), used_by_shell());
    // Removal sets the folder aside and asks again.
    let aside = home.path.join("aside");
    fs::rename(home.cache(), &aside).unwrap();
    assert_eq!(home.usage(&aside), used_by_shell());
    assert_eq!(home.usage(&home.cache()), Usage::Idle);
}

#[test]
fn a_running_program_holds_its_folder() {
    let home = Home::with_cache();
    let tool = home.shell(".cache/uv/bin/tool", 0o755);
    let _running = Running::start(Command::new(tool).args(["-c", "read x"]));
    assert_eq!(
        home.usage(&home.cache()),
        Usage::InUse {
            by: vec!["tool".into()]
        }
    );
}

#[test]
fn a_deleted_file_still_holds_its_folder() {
    let home = Home::with_cache();
    let path = home.cache().join("log");
    let _running = Running::start(waiting().stdout(File::create(&path).unwrap()));
    fs::remove_file(path).unwrap();
    assert_eq!(home.usage(&home.cache()), used_by_shell());
}

#[test]
fn an_ended_process_that_is_still_listed_changes_nothing() {
    let home = Home::with_cache();
    let mut ended = waiting()
        .current_dir(home.cache())
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let status = format!("/proc/{}/status", ended.id());
    while !fs::read_to_string(&status).unwrap().contains("(zombie)") {
        std::thread::yield_now();
    }
    assert_eq!(home.usage(&home.cache()), Usage::Idle);
    ended.wait().unwrap();
}

#[test]
fn a_process_that_cannot_be_read_leaves_usage_unknown() {
    let home = Home::with_cache();
    let closed = home.shell("bin/closed", 0o111);
    let running = Running::start(Command::new(closed).args(["-c", "read x"]));
    assert_eq!(home.usage(&home.cache()), Usage::NotChecked);
    drop(running);
    assert_eq!(home.usage(&home.cache()), Usage::Idle);
}

/// Browsers and programs built on them keep helpers that nobody may look into.
#[test]
#[ignore = "needs Google Chrome"]
fn an_open_browser_does_not_hide_what_is_in_use() {
    let home = Home::with_cache();
    let profile = home.path.join("profile");
    let mut chrome = Command::new("google-chrome")
        .args([
            "--headless=new",
            "--disable-gpu",
            "--remote-debugging-port=0",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("about:blank")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Written once the browser and its helpers run.
    let ready = profile.join("DevToolsActivePort");
    for _ in 0..100 {
        if ready.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let started = ready.exists();
    let usage = home.usage(&home.cache());
    let in_profile = home.usage(&profile);
    chrome.kill().unwrap();
    chrome.wait().unwrap();
    assert!(started);
    assert_eq!(usage, Usage::Idle);
    assert!(matches!(in_profile, Usage::InUse { .. }), "{in_profile:?}");
}
