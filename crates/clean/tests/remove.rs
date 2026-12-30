//! Removals in a temporary home, including the ones that must not happen.
#![allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::{SystemTime, UNIX_EPOCH},
};

use freespace_clean::{Cleaner, Refusal, Stage, history, kept};
use freespace_rules::{
    Candidate, Catalog, Kind, Machine, OpenPath, Scratch, analyse, data_dir, scan_options,
};
use freespace_scan::scan;
use freespace_verdict::{Hold, Verdict};

const TASK: &str = "worktrees/task";
const CACHE: &str = ".npm/_cacache";

struct Home {
    _temp: tempfile::TempDir,
    path: PathBuf,
}

impl Home {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let path = dunce::canonicalize(temp.path()).unwrap();
        Self { _temp: temp, path }
    }

    fn with_cache() -> Self {
        let home = Self::new();
        home.write(".npm/_cacache/blob", &"x".repeat(12_000_000));
        home
    }

    /// A clean, pushed worktree with a `.env` that exists only there.
    fn with_worktree() -> Self {
        let home = Self::new();
        fs::create_dir_all(home.at("remote")).unwrap();
        home.git("remote", &["init", "-q", "--bare"]);
        home.write("app/main.py", "print()");
        home.write("app/.gitignore", ".env\nmedia/\nnode_modules\n");
        home.git("app", &["init", "-q", "-b", "main"]);
        home.git("app", &["add", "."]);
        home.git("app", &["commit", "-qm", "start"]);
        home.git("app", &["remote", "add", "origin", "../remote"]);
        home.git("app", &["push", "-q", "origin", "main"]);
        home.git(
            "app",
            &["worktree", "add", "-q", "--detach", "../worktrees/task"],
        );
        home.write("worktrees/task/.env", "KEY=1");
        home.write("worktrees/task/backend/media/film", "film");
        home.write("worktrees/task/node_modules/lib.js", &"x".repeat(2_000_000));
        home
    }

    fn at(&self, path: &str) -> PathBuf {
        self.path.join(path)
    }

    fn write(&self, path: &str, text: &str) {
        fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
        fs::write(self.at(path), text).unwrap();
    }

    fn git(&self, dir: &str, args: &[&str]) -> String {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-C"])
            .arg(self.at(dir))
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// Five days from now, with `open` in use.
    fn machine(&self, open: &[&Path]) -> Machine {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        Machine {
            home: self.path.clone(),
            now: now.as_secs() as i64 + 5 * 86_400,
            programs: HashSet::new(),
            apps: vec![],
            disk_used: None,
            full_access: false,
            scratch: Scratch::default(),
            open: Some(
                open.iter()
                    .map(|p| OpenPath {
                        path: p.to_path_buf(),
                        program: "node".into(),
                        whole: false,
                    })
                    .collect(),
            ),
            ask_about_files: false,
            check_docker: false,
        }
    }

    fn candidate(&self, path: &str) -> Candidate {
        let tree = scan(&self.path, &scan_options(&self.path)).unwrap();
        let report = analyse(&tree, &self.machine(&[]), &Catalog::built_in().unwrap());
        let found = report
            .candidates
            .into_iter()
            .find(|c| c.path() == Some(&self.at(path)));
        found.unwrap()
    }

    fn remove(&self, candidate: &Candidate) -> Result<freespace_clean::Removed, Refusal> {
        self.remove_with(candidate, &mut || self.machine(&[]))
    }

    fn remove_with(
        &self,
        candidate: &Candidate,
        facts: &mut dyn FnMut() -> Machine,
    ) -> Result<freespace_clean::Removed, Refusal> {
        let (mut cleaner, _) = Cleaner::open(&self.path).unwrap();
        cleaner.remove(candidate, &Catalog::built_in().unwrap(), facts)
    }

    fn stage(&self) -> Stage {
        history(&self.path).unwrap().last().unwrap().stage
    }

    /// The only folder set aside at the moment.
    fn aside(&self) -> PathBuf {
        let mut all = fs::read_dir(data_dir(&self.path).join("removing")).unwrap();
        all.next().unwrap().unwrap().path()
    }

    fn assert_worktree_intact(&self) {
        assert_eq!(
            fs::read_to_string(self.at("worktrees/task/.env")).unwrap(),
            "KEY=1"
        );
        assert!(self.at("worktrees/task/backend/media/film").exists());
        assert!(self.at("worktrees/task/node_modules/lib.js").exists());
        self.git(TASK, &["status"]);
    }
}

#[test]
fn a_cache_goes_away_and_history_remembers_it() {
    let home = Home::with_cache();
    let removed = home.remove(&home.candidate(CACHE)).unwrap();
    assert!(removed.unfinished.is_none());
    assert!(!home.at(CACHE).exists());
    assert!(home.at(".npm").exists());
    let records = history(&home.path).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].stage, Stage::Done);
    assert_eq!(records[0].entry.path, Some(home.at(CACHE)));
}

#[test]
fn a_worktree_keeps_its_own_files_and_can_be_added_back() {
    let home = Home::with_worktree();
    let commit = home.git(TASK, &["rev-parse", "HEAD"]);
    let removed = home.remove(&home.candidate(TASK)).unwrap();
    assert!(!home.at(TASK).exists());
    assert!(!home.git("app", &["worktree", "list"]).contains("task"));

    let kept = kept(&home.path, &removed.entry).unwrap();
    assert_eq!(removed.kept.as_ref(), Some(&kept));
    assert_eq!(fs::read_to_string(kept.join(".env")).unwrap(), "KEY=1");
    assert_eq!(
        fs::read_to_string(kept.join("backend/media/film")).unwrap(),
        "film"
    );

    let origin = removed.entry.worktree.unwrap();
    assert_eq!(origin.commit, commit.trim());
    let path = home.at(TASK);
    home.git(
        "app/.git",
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            path.to_str().unwrap(),
            &origin.commit,
        ],
    );
    assert!(home.at("worktrees/task/main.py").exists());
}

#[test]
fn work_added_after_the_scan_stops_the_removal() {
    let home = Home::with_worktree();
    let candidate = home.candidate(TASK);
    home.write("worktrees/task/new.py", "work");
    let refusal = home.remove(&candidate).unwrap_err();
    assert!(
        matches!(&refusal, Refusal::NoLongerSafe(Verdict::Keep { holds })
            if holds[..] == [Hold::UnsavedChanges { files: 1 }]),
        "{refusal:?}"
    );
    home.assert_worktree_intact();
    assert!(history(&home.path).unwrap().is_empty());
}

#[test]
fn a_container_started_during_the_removal_puts_the_folder_back() {
    let home = Home::with_worktree();
    let candidate = home.candidate(TASK);
    let mut calls = 0;
    let refusal = home
        .remove_with(&candidate, &mut || {
            calls += 1;
            let mut machine = home.machine(&[]);
            if calls == 2 {
                // It works on the folder around, which the item has just left.
                machine.open = Some(vec![OpenPath {
                    path: home.at(TASK).parent().unwrap().into(),
                    program: "shop".into(),
                    whole: true,
                }]);
            }
            machine
        })
        .unwrap_err();
    assert!(matches!(refusal, Refusal::UsedMeanwhile), "{refusal:?}");
    assert!(home.at(TASK).join("backend").is_dir());
}

#[test]
fn anything_that_happens_during_the_removal_puts_the_folder_back() {
    // Each change is made between the first check and the second one.
    type Change = fn(&Home) -> Vec<PathBuf>;
    let changes: [Change; 3] = [
        |home| vec![home.aside().join("backend")],
        |home| {
            fs::write(home.aside().join("new.py"), "work").unwrap();
            vec![]
        },
        |home| {
            fs::write(home.aside().join("backend/media2.env"), "KEY=2").unwrap();
            vec![]
        },
    ];
    for change in changes {
        let home = Home::with_worktree();
        let candidate = home.candidate(TASK);
        let mut calls = 0;
        let refusal = home
            .remove_with(&candidate, &mut || {
                calls += 1;
                let open = if calls == 2 { change(&home) } else { vec![] };
                home.machine(&open.iter().map(PathBuf::as_path).collect::<Vec<_>>())
            })
            .unwrap_err();
        assert!(matches!(refusal, Refusal::UsedMeanwhile), "{refusal:?}");
        assert_eq!(home.stage(), Stage::PutBack);
        home.assert_worktree_intact();
    }
}

#[cfg(unix)]
#[test]
fn a_folder_swapped_for_a_link_is_not_followed() {
    let home = Home::with_cache();
    let candidate = home.candidate(CACHE);
    fs::rename(home.at(CACHE), home.at("precious")).unwrap();
    std::os::unix::fs::symlink(home.at("precious"), home.at(CACHE)).unwrap();
    assert!(matches!(
        home.remove(&candidate).unwrap_err(),
        Refusal::Gone
    ));
    assert!(home.at("precious/blob").exists());
}

#[cfg(unix)]
#[test]
fn links_inside_a_removed_folder_do_not_lead_deletion_outside() {
    let home = Home::with_cache();
    home.write("precious/file", "x");
    std::os::unix::fs::symlink(home.at("precious"), home.at(".npm/_cacache/link")).unwrap();
    home.remove(&home.candidate(CACHE)).unwrap();
    assert!(home.at("precious/file").exists());
}

#[cfg(unix)]
#[test]
fn write_protected_folders_are_removed() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::with_cache();
    home.write(".npm/_cacache/locked/file", "x");
    fs::set_permissions(
        home.at(".npm/_cacache/locked"),
        fs::Permissions::from_mode(0o555),
    )
    .unwrap();
    assert!(
        home.remove(&home.candidate(CACHE))
            .unwrap()
            .unfinished
            .is_none()
    );
    assert_eq!(
        fs::read_dir(data_dir(&home.path).join("removing"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn questions_are_never_removed() {
    let home = Home::new();
    home.write(".ghost/data", &"x".repeat(2_000_000));
    let candidate = home.candidate(".ghost");
    assert_eq!(candidate.kind, Kind::Orphan);
    assert!(home.remove(&candidate).is_err());
    assert!(home.at(".ghost/data").exists());
}

#[test]
fn only_one_removal_runs_at_a_time() {
    let home = Home::new();
    let (_first, _) = Cleaner::open(&home.path).unwrap();
    let error = Cleaner::open(&home.path).err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::ResourceBusy);
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir(to).unwrap();
    for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Runs a full removal, then rebuilds the disk as it was when the power went out.
fn interrupted(stage_reached: &str) -> (Home, PathBuf) {
    let home = Home::with_worktree();
    let spare = home.at("spare");
    copy(&home.at(TASK), &spare);
    let admin = home.at("app/.git/worktrees/task");
    let admin_spare = home.at("admin");
    copy(&admin, &admin_spare);
    let removed = home.remove(&home.candidate(TASK)).unwrap();

    let data = data_dir(&home.path);
    let aside = data.join("removing").join(&removed.entry.id);
    fs::create_dir_all(admin.parent().unwrap()).unwrap();
    fs::rename(admin_spare, admin).unwrap();
    fs::rename(spare, &aside).unwrap();
    // `.env` had been moved to the kept folder, `media` had not.
    fs::remove_file(aside.join(".env")).unwrap();
    fs::remove_dir_all(data.join("kept").join(&removed.entry.id).join("backend")).unwrap();

    let file = data.join("history.jsonl");
    let text = fs::read_to_string(&file).unwrap();
    let end = match stage_reached {
        "started" => text.find('\n').unwrap() + 1,
        _ => text.trim_end().rfind('\n').unwrap() + 1,
    };
    // The next line was being written.
    fs::write(&file, format!("{}{{\"event\":\"sta", &text[..end])).unwrap();
    (home, aside)
}

#[test]
fn an_interruption_before_deletion_is_undone() {
    let (home, _) = interrupted("started");
    let (cleaner, recovered) = Cleaner::open(&home.path).unwrap();
    drop(cleaner);
    assert_eq!(recovered.len(), 1);
    assert_eq!(*recovered[0].result.as_ref().unwrap(), Stage::PutBack);
    home.assert_worktree_intact();
    assert_eq!(home.stage(), Stage::PutBack);
    assert!(Cleaner::open(&home.path).unwrap().1.is_empty());
}

#[test]
fn an_interruption_during_deletion_is_finished() {
    let (home, aside) = interrupted("deleting");
    let (_cleaner, recovered) = Cleaner::open(&home.path).unwrap();
    assert_eq!(*recovered[0].result.as_ref().unwrap(), Stage::Done);
    assert!(!aside.exists() && !home.at(TASK).exists());
    assert!(!home.git("app", &["worktree", "list"]).contains("task"));
    let entry = &history(&home.path).unwrap()[0].entry;
    assert!(kept(&home.path, entry).unwrap().join(".env").exists());
}

#[test]
fn putting_back_never_overwrites_a_new_folder() {
    let (home, aside) = interrupted("started");
    home.write("worktrees/task/new", "x");
    let (_cleaner, recovered) = Cleaner::open(&home.path).unwrap();
    assert_eq!(
        recovered[0].result.as_ref().unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert!(home.at("worktrees/task/new").exists());
    assert!(aside.join(".env").exists() && aside.join("backend/media/film").exists());
}

#[cfg(target_os = "macos")]
#[test]
fn files_that_resist_are_reported_and_retried() {
    let home = Home::with_cache();
    let flag = |flag: &str, path: &Path| {
        assert!(
            Command::new("chflags")
                .arg(flag)
                .arg(path)
                .status()
                .unwrap()
                .success()
        );
    };
    flag("uchg", &home.at(".npm/_cacache/blob"));
    let removed = home.remove(&home.candidate(CACHE)).unwrap();
    assert!(removed.unfinished.is_some());
    assert_eq!(home.stage(), Stage::Deleting);
    flag("nouchg", &home.aside().join("blob"));
    let (_cleaner, recovered) = Cleaner::open(&home.path).unwrap();
    assert_eq!(*recovered[0].result.as_ref().unwrap(), Stage::Done);
}

#[test]
fn a_line_cut_by_a_crash_does_not_spoil_the_journal() {
    let home = Home::with_cache();
    home.remove(&home.candidate(CACHE)).unwrap();
    let path = data_dir(&home.path).join("history.jsonl");
    let whole = fs::read(&path).unwrap();
    fs::write(&path, [whole.as_slice(), b"{\"event\":\"sta"].concat()).unwrap();

    home.write(".npm/_cacache/blob", &"x".repeat(12_000_000));
    home.remove(&home.candidate(CACHE)).unwrap();

    assert!(fs::read(&path).unwrap().starts_with(&whole));
    let stages: Vec<Stage> = history(&home.path)
        .unwrap()
        .iter()
        .map(|r| r.stage)
        .collect();
    assert_eq!(stages, [Stage::Done, Stage::Done]);
}

/// Newer than anything a test writes.
const LATER: i64 = i64::MAX;

fn discard(
    home: &Home,
    candidate: &Candidate,
    since: i64,
    machine: &Machine,
) -> Result<freespace_clean::Removed, Refusal> {
    let bin = home.at("bin");
    fs::create_dir_all(&bin).unwrap();
    let (mut cleaner, _) = Cleaner::open(&home.path).unwrap();
    cleaner.discard(
        candidate,
        since,
        machine,
        &Catalog::built_in().unwrap(),
        &mut |path| fs::rename(path, bin.join(path.file_name().unwrap())),
    )
}

fn with_leftover() -> (Home, Candidate) {
    let home = Home::new();
    home.write(".ghost/data", &"x".repeat(2_000_000));
    let candidate = home.candidate(".ghost");
    (home, candidate)
}

#[test]
fn a_question_goes_to_the_trash_when_the_user_says_so() {
    let (home, candidate) = with_leftover();
    discard(&home, &candidate, LATER, &home.machine(&[])).unwrap();
    assert!(home.at("bin/.ghost/data").exists() && !home.at(".ghost").exists());
    assert_eq!(home.stage(), Stage::Trashed);
}

#[test]
fn a_cache_of_an_unknown_program_goes_to_the_trash() {
    let home = Home::new();
    home.write("Library/Caches/odd/data", &"x".repeat(60_000_000));
    let candidate = home.candidate("Library/Caches/odd");
    discard(&home, &candidate, LATER, &home.machine(&[])).unwrap();
    assert!(home.at("bin/odd/data").exists());
}

#[test]
fn outside_home_only_what_is_directly_in_a_temporary_folder_can_go() {
    let home = Home::new();
    let outside = tempfile::tempdir().unwrap();
    let outside = dunce::canonicalize(outside.path()).unwrap();
    fs::create_dir_all(outside.join("T/build/deep")).unwrap();
    fs::write(outside.join("T/build/deep/data"), "x").unwrap();
    home.write(".ghost/data", &"x".repeat(2_000_000));
    let at = |path: &str| Candidate {
        kind: freespace_rules::Kind::Personal,
        location: freespace_rules::Location::Path(outside.join(path)),
        ..home.candidate(".ghost")
    };
    let machine = Machine {
        scratch: Scratch {
            temporary: vec![outside.join("T")],
            ..Scratch::default()
        },
        ..home.machine(&[])
    };
    for path in ["T", "T/build/deep"] {
        let result = discard(&home, &at(path), LATER, &machine);
        assert!(matches!(result, Err(Refusal::UnexpectedPlace)), "{path}");
    }
    let elsewhere = discard(&home, &at("T/build"), LATER, &home.machine(&[]));
    assert!(matches!(elsewhere, Err(Refusal::UnexpectedPlace)));
    assert!(outside.join("T/build/deep/data").exists());
    discard(&home, &at("T/build"), LATER, &machine).unwrap();
    assert!(!outside.join("T/build").exists());
}

#[test]
fn nothing_goes_to_the_trash_when_it_is_used_changed_or_unchecked() {
    let (home, candidate) = with_leftover();
    let open = home.at(".ghost/data");
    let used = discard(&home, &candidate, LATER, &home.machine(&[&open]));
    assert!(matches!(
        used,
        Err(Refusal::NoLongerSafe(Verdict::Keep { .. }))
    ));
    let unchecked = Machine {
        open: None,
        ..home.machine(&[])
    };
    let unchecked = discard(&home, &candidate, LATER, &unchecked);
    assert!(matches!(
        unchecked,
        Err(Refusal::NoLongerSafe(Verdict::Decide { .. }))
    ));
    // Written after the scan the user looked at.
    let changed = discard(&home, &candidate, 1, &home.machine(&[]));
    assert!(matches!(changed, Err(Refusal::Gone)));
    assert!(home.at(".ghost/data").exists());
    assert!(history(&home.path).unwrap().is_empty());
}

#[test]
fn work_that_appeared_in_a_worktree_keeps_it_out_of_the_trash() {
    let home = Home::with_worktree();
    let mut candidate = home.candidate(TASK);
    candidate.verdict = Verdict::Decide { doubts: vec![] };
    home.write("worktrees/task/main.py", "new work");
    let result = discard(&home, &candidate, LATER, &home.machine(&[]));
    assert!(matches!(
        result,
        Err(Refusal::NoLongerSafe(Verdict::Keep { .. }))
    ));
    assert!(home.at(TASK).exists());
}

#[test]
fn safe_items_and_places_outside_home_are_not_for_the_trash() {
    let home = Home::with_cache();
    let safe = home.candidate(CACHE);
    let (_other, mut outside) = with_leftover();
    outside.name = "elsewhere".into();
    for candidate in [safe, outside] {
        let result = discard(&home, &candidate, LATER, &home.machine(&[]));
        assert!(matches!(result, Err(Refusal::UnexpectedPlace)));
        assert!(candidate.path().unwrap().exists());
    }
}

#[test]
fn a_failed_or_interrupted_move_to_the_trash_is_settled() {
    let (home, candidate) = with_leftover();
    let (mut cleaner, _) = Cleaner::open(&home.path).unwrap();
    let result = cleaner.discard(
        &candidate,
        LATER,
        &home.machine(&[]),
        &Catalog::built_in().unwrap(),
        &mut |_| Err(io::ErrorKind::PermissionDenied.into()),
    );
    assert!(matches!(result, Err(Refusal::Failed(_))));
    assert!(home.at(".ghost/data").exists());
    assert_eq!(home.stage(), Stage::PutBack);
    drop(cleaner);

    // The power went out after the move and before the journal heard of it.
    discard(&home, &candidate, LATER, &home.machine(&[])).unwrap();
    let path = data_dir(&home.path).join("history.jsonl");
    let text = fs::read_to_string(&path).unwrap();
    let cut = text.trim_end().rfind('\n').unwrap() + 1;
    fs::write(&path, &text[..cut]).unwrap();
    let (_, recovered) = Cleaner::open(&home.path).unwrap();
    assert_eq!(*recovered[0].result.as_ref().unwrap(), Stage::Trashed);
}
