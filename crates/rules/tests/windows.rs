//! Real programs that use a folder in every way Windows knows.
#![cfg(windows)]
#![allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.

use std::{
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Child, ChildStdout, Command, Stdio},
    time::{Duration, Instant},
};

use freespace_rules::{Candidate, Catalog, Kind, Machine, analyse, recheck, scan_options};
use freespace_scan::scan;
use freespace_verdict::{Usage, Verdict};

struct Home {
    _temp: tempfile::TempDir,
    path: PathBuf,
}

impl Home {
    fn with_cache() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let path = dunce::canonicalize(temp.path()).unwrap();
        fs::create_dir_all(path.join("AppData/Local/uv/cache/deep/er")).unwrap();
        let home = Self { _temp: temp, path };
        fs::write(home.blob(), vec![1; 12_000_000]).unwrap();
        for i in 0..300 {
            fs::write(home.cache().join(format!("{i}")), "x").unwrap();
        }
        home
    }

    fn cache(&self) -> PathBuf {
        self.path
            .join("AppData")
            .join("Local")
            .join("uv")
            .join("cache")
    }

    fn blob(&self) -> PathBuf {
        self.cache().join("deep").join("er").join("blob")
    }

    fn usage(&self, seconds: u64) -> Usage {
        let machine = Machine::current(&self.path, false).unwrap();
        machine.ask_usage(&self.cache(), Instant::now() + Duration::from_secs(seconds))
    }

    fn verdict(&self) -> Verdict {
        let machine = Machine::current(&self.path, false).unwrap();
        let tree = scan(&self.path, &scan_options(&self.path)).unwrap();
        let report = analyse(&tree, &machine, &Catalog::built_in().unwrap());
        let mut found = report.candidates.into_iter();
        found.find(|c| c.kind == Kind::Known).unwrap().verdict
    }

    /// Checks that the folder is in use while `running` lives, and free afterwards.
    fn is_held_by(&self, running: Running, program: &str) {
        let Usage::InUse { by } = self.usage(60) else {
            panic!("nobody was found");
        };
        assert_eq!(by, [program]);
        assert!(matches!(self.verdict(), Verdict::Keep { .. }));
        drop(running);
        assert_eq!(self.usage(60), Usage::Idle);
    }
}

const MAP: &str = "Add-Type -Assembly System.Core -ErrorAction SilentlyContinue; \
    $s = [IO.File]::Open($p, 'Open', 'ReadWrite', 'ReadWrite'); \
    $m = [IO.MemoryMappedFiles.MemoryMappedFile]::CreateFromFile($s, [NullString]::Value, 0, 'ReadWrite', $null, 'None', $false); \
    $v = $m.CreateViewAccessor(); $m.Dispose(); $s.Dispose()";

/// A program that waits until it is dropped.
struct Running(Child, BufReader<ChildStdout>);

impl Running {
    /// The program has to say something once it is ready.
    fn start(command: &mut Command) -> Self {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        out.read_line(&mut line).unwrap();
        assert!(line.contains("ready"), "{line}");
        Self(child, out)
    }

    /// Lets the program go on and returns what it says.
    fn answer(&mut self) -> String {
        drop(self.0.stdin.take());
        let mut line = String::new();
        self.1.read_line(&mut line).unwrap();
        line.trim().into()
    }

    fn script(home: &Home, text: &str) -> Self {
        let text = format!(
            "$ErrorActionPreference = 'Stop'; $p = '{}'; {text}; 'ready'; $null = [Console]::In.ReadLine()",
            home.blob().display()
        );
        Self::start(Command::new("powershell").args(["-NoProfile", "-Command", &text]))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

fn shell(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.args(["/d", "/c", "echo ready& set /p x="]);
    command
}

#[test]
fn an_idle_folder_is_safe() {
    let home = Home::with_cache();
    assert_eq!(home.usage(60), Usage::Idle);
    assert_eq!(home.verdict(), Verdict::Safe { save_first: vec![] });
}

#[test]
fn a_file_open_for_sharing_holds_its_folder() {
    let home = Home::with_cache();
    let script = "$f = [IO.File]::Open($p, 'Open', 'Read', 'ReadWrite, Delete')";
    home.is_held_by(Running::script(&home, script), "powershell");
}

#[test]
fn a_file_open_for_one_program_only_holds_its_folder() {
    let home = Home::with_cache();
    let script = "$f = [IO.File]::Open($p, 'Open', 'ReadWrite', 'None')";
    home.is_held_by(Running::script(&home, script), "powershell");
}

/// The one way of using a file that is not noticed, because nothing breaks.
#[test]
fn a_program_keeps_a_file_in_memory_after_it_was_deleted() {
    let home = Home::with_cache();
    let mut running = Running::script(
        &home,
        &format!(
            "{MAP}; 'ready'; $null = [Console]::In.ReadLine(); 'read ' + $v.ReadByte(11999999)"
        ),
    );
    fs::remove_dir_all(home.cache()).unwrap();
    assert_eq!(running.answer(), "read 1");
}

#[test]
fn a_loaded_library_holds_its_folder() {
    let home = Home::with_cache();
    // The name does not matter to Windows.
    let library = home.cache().join("library.node");
    let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
    fs::copy(system.join("System32").join("version.dll"), &library).unwrap();
    let script = format!(
        "Add-Type -Namespace N -Name K -MemberDefinition '[DllImport(\"kernel32\", CharSet = CharSet.Unicode)] public static extern IntPtr LoadLibrary(string p);'; \
         if ([N.K]::LoadLibrary('{}') -eq 0) {{ throw 'not loaded' }}",
        library.display()
    );
    home.is_held_by(Running::script(&home, &script), "powershell");
}

/// Prints how long it takes. A cache with many files must not run out of time.
#[test]
fn thousands_of_files_are_checked_quickly() {
    let home = Home::with_cache();
    for i in 0..20 {
        let dir = home.cache().join(format!("many-{i}"));
        fs::create_dir(&dir).unwrap();
        for j in 0..1000 {
            fs::write(dir.join(format!("{j}")), "text").unwrap();
        }
    }
    let start = Instant::now();
    assert_eq!(home.usage(60), Usage::Idle);
    println!("20,000 files: {:?}", start.elapsed());
}

#[test]
fn asking_changes_nothing() {
    let home = Home::with_cache();
    let look = || fs::metadata(home.cache()).unwrap().modified().unwrap();
    let before = look();
    assert_eq!(home.usage(60), Usage::Idle);
    assert_eq!(look(), before);
    assert!(home.blob().exists());
}

#[test]
fn a_working_directory_holds_the_folders_above() {
    let home = Home::with_cache();
    let inside = home.cache().join("deep").join("er");
    let running = Running::start(shell(Path::new("cmd.exe")).current_dir(inside));
    home.is_held_by(running, "cmd");
}

#[test]
fn a_running_program_holds_its_folder() {
    let home = Home::with_cache();
    let tool = home.cache().join("tool.exe");
    let original = PathBuf::from(std::env::var_os("ComSpec").unwrap());
    fs::copy(original, &tool).unwrap();
    home.is_held_by(Running::start(&mut shell(&tool)), "tool");
}

/// Chrome with 60 MB in its cache, and its history next to it.
fn chrome() -> (Home, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let path = dunce::canonicalize(temp.path()).unwrap();
    let profile = path.join(r"AppData\Local\Google\Chrome\User Data");
    let cache = profile.join(r"Default\Cache\Cache_Data");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("index"), "x").unwrap();
    fs::write(cache.join("f_1"), vec![1; 60_000_000]).unwrap();
    fs::write(profile.join("Local State"), "{}").unwrap();
    fs::write(profile.join(r"Default\History"), "mine").unwrap();
    (Home { _temp: temp, path }, profile)
}

fn caches(home: &Home) -> Vec<Candidate> {
    let machine = Machine::current(&home.path, false).unwrap();
    let tree = scan(&home.path, &scan_options(&home.path)).unwrap();
    let report = analyse(&tree, &machine, &Catalog::built_in().unwrap());
    let found = report.candidates.into_iter();
    found.filter(|c| c.kind == Kind::Known).collect()
}

#[test]
fn the_cache_of_a_browser_is_safe_only_when_the_browser_is_closed() {
    let (home, profile) = chrome();
    let found = caches(&home);
    let [cache] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(cache.name, "Chrome: Cache");
    assert_eq!(cache.path().unwrap(), profile.join(r"Default\Cache"));
    assert_eq!(cache.verdict, Verdict::Safe { save_first: vec![] });

    // Nothing in the cache itself is open.
    let script = format!(
        "$f = [IO.File]::Open('{}', 'Open', 'Read', 'ReadWrite, Delete')",
        profile.join(r"Default\History").display()
    );
    let running = Running::script(&home, &script);
    assert!(matches!(caches(&home)[0].verdict, Verdict::Keep { .. }));
    // The second look before a removal reads the cache alone and must notice it too.
    let again = || {
        let machine = Machine::current(&home.path, false).unwrap();
        let found = recheck(cache, &machine, &Catalog::built_in().unwrap());
        found.unwrap().unwrap().verdict
    };
    assert!(matches!(again(), Verdict::Keep { .. }));
    drop(running);
    assert_eq!(again(), Verdict::Safe { save_first: vec![] });
}

#[test]
fn a_cache_without_a_profile_is_not_offered() {
    let (home, profile) = chrome();
    fs::remove_file(profile.join("Local State")).unwrap();
    assert!(caches(&home).is_empty());
}

/// Everything above stands on this: what runs keeps its profile open.
#[test]
#[ignore = "needs Google Chrome and Microsoft Edge"]
fn real_browsers_keep_their_profile_open() {
    let programs = PathBuf::from(std::env::var_os("ProgramFiles").unwrap());
    let edge = PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap());
    for browser in [
        programs.join(r"Google\Chrome\Application\chrome.exe"),
        edge.join(r"Microsoft\Edge\Application\msedge.exe"),
    ] {
        let temp = tempfile::tempdir().unwrap();
        let profile = dunce::canonicalize(temp.path()).unwrap().join("profile");
        let mut running = Command::new(&browser)
            .args(["--headless=new", "--disable-gpu", "--no-first-run"])
            .arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg("about:blank")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // Written once the browser and its helpers run.
        for _ in 0..300 {
            if profile.join("DevToolsActivePort").exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let started = profile.join("DevToolsActivePort").exists();
        let machine = Machine::current(temp.path(), false).unwrap();
        // Long enough for the browser to settle down after the start.
        std::thread::sleep(Duration::from_secs(5));
        let usage = machine.ask_usage(&profile, Instant::now() + Duration::from_secs(60));
        let state = profile.join("Local State").is_file();
        let index = profile.join(r"Default\Cache\Cache_Data\index").is_file();
        running.kill().unwrap();
        running.wait().unwrap();
        assert!(started, "{browser:?} did not start");
        assert!(
            matches!(usage, Usage::InUse { .. }),
            "{browser:?}: {usage:?}"
        );
        assert!(state && index, "{browser:?}: state {state}, cache {index}");
    }
}

#[test]
fn no_time_to_ask_leaves_usage_unknown() {
    let home = Home::with_cache();
    let machine = Machine::current(&home.path, false).unwrap();
    let past = Instant::now() - Duration::from_secs(1);
    assert_eq!(machine.ask_usage(&home.cache(), past), Usage::NotChecked);
}
