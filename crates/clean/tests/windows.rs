//! Removal with the facts Windows really gives.
#![cfg(windows)]
#![allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.

use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
};

use freespace_clean::{Cleaner, Refusal, Removed, Stage, history};
use freespace_rules::{Candidate, Catalog, Kind, Machine, analyse, data_dir, scan_options};
use freespace_scan::scan;
use freespace_verdict::Verdict;

struct Home {
    _temp: tempfile::TempDir,
    path: PathBuf,
}

impl Home {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let path = dunce::canonicalize(temp.path()).unwrap();
        let home = Self { _temp: temp, path };
        fs::create_dir_all(home.cache().join("deep")).unwrap();
        fs::write(home.cache().join("deep").join("blob"), vec![1; 12_000_000]).unwrap();
        // Git and Go protect what they keep.
        let guarded = home.cache().join("guarded");
        fs::write(&guarded, "x").unwrap();
        let mut permissions = fs::metadata(&guarded).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&guarded, permissions).unwrap();
        home
    }

    fn cache(&self) -> PathBuf {
        self.path
            .join("AppData")
            .join("Local")
            .join("uv")
            .join("cache")
    }

    fn machine(&self) -> Machine {
        Machine::current(&self.path, false).unwrap()
    }

    fn candidate(&self) -> Candidate {
        let tree = scan(&self.path, &scan_options(&self.path)).unwrap();
        let report = analyse(&tree, &self.machine(), &Catalog::built_in().unwrap());
        let mut found = report.candidates.into_iter();
        found.find(|c| c.kind == Kind::Known).unwrap()
    }

    fn remove(
        &self,
        candidate: &Candidate,
        facts: &mut dyn FnMut() -> Machine,
    ) -> Result<Removed, Refusal> {
        let (mut cleaner, _) = Cleaner::open(&self.path).unwrap();
        cleaner.remove(candidate, &Catalog::built_in().unwrap(), facts)
    }
}

#[test]
fn an_idle_cache_goes_away() {
    let home = Home::new();
    let candidate = home.candidate();
    assert_eq!(candidate.verdict, Verdict::Safe { save_first: vec![] });
    let removed = home.remove(&candidate, &mut || home.machine()).unwrap();
    assert!(removed.unfinished.is_none(), "{:?}", removed.unfinished);
    assert!(!home.cache().exists());
    let left = fs::read_dir(data_dir(&home.path).join("removing")).unwrap();
    assert_eq!(left.count(), 0);
}

#[test]
fn a_program_that_starts_during_removal_keeps_the_folder() {
    let home = Home::new();
    let candidate = home.candidate();
    let (mut asked, mut running) = (0, None);
    let result = home.remove(&candidate, &mut || {
        asked += 1;
        // After the first check nothing used it. This is before the second one.
        if asked == 2 {
            let removing = data_dir(&home.path).join("removing");
            let aside = fs::read_dir(removing).unwrap().next().unwrap().unwrap();
            let tool = aside.path().join("tool.exe");
            fs::copy(std::env::var_os("ComSpec").unwrap(), &tool).unwrap();
            let child = Command::new(tool)
                .args(["/d", "/c", "set /p x="])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .spawn();
            running = Some(child.unwrap());
        }
        home.machine()
    });
    assert!(matches!(result, Err(Refusal::UsedMeanwhile)), "{result:?}");
    assert!(home.cache().join("deep").join("blob").exists());
    assert_eq!(
        history(&home.path).unwrap().last().unwrap().stage,
        Stage::PutBack
    );
    let mut running = running.unwrap();
    drop(running.stdin.take());
    running.wait().unwrap();
}

#[test]
fn a_program_that_works_in_the_folder_is_never_disturbed() {
    let home = Home::new();
    let candidate = home.candidate();
    let mut running = Command::new("cmd")
        .args(["/d", "/c", "set /p x="])
        .current_dir(home.cache().join("deep"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let result = home.remove(&candidate, &mut || home.machine());
    assert!(
        matches!(result, Err(Refusal::NoLongerSafe(Verdict::Keep { .. }))),
        "{result:?}"
    );
    // The same when the first check missed it: Windows does not let the folder move.
    let mut blind = || Machine {
        ask_about_files: false,
        open: Some(vec![]),
        ..home.machine()
    };
    let result = home.remove(&candidate, &mut blind);
    assert!(matches!(result, Err(Refusal::UsedMeanwhile)), "{result:?}");
    assert!(home.cache().join("deep").join("blob").exists());
    drop(running.stdin.take());
    running.wait().unwrap();
}
