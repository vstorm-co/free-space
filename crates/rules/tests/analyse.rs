//! Real git repositories and folders in a temporary home.
#![allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use freespace_rules::{
    App, Candidate, Catalog, Kind, Machine, OpenPath, Report, Topic, analyse, scan_options,
};
use freespace_scan::scan;
use freespace_verdict::{Doubt, Hold, Verdict};

const DAY: u64 = 86_400;

struct Home {
    _temp: tempfile::TempDir,
    path: PathBuf,
    open: Option<Vec<OpenPath>>,
    programs: HashSet<String>,
    apps: Vec<App>,
}

impl Home {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let path = dunce::canonicalize(temp.path()).unwrap();
        Self {
            _temp: temp,
            path,
            open: Some(vec![]),
            programs: HashSet::new(),
            apps: vec![],
        }
    }

    fn write(&self, path: &str, bytes: usize) {
        let path = self.path.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    fn used(&self, path: &str) -> Option<Vec<OpenPath>> {
        Some(vec![OpenPath {
            path: self.path.join(path),
            program: "node".into(),
            whole: false,
        }])
    }

    fn mounted(&self, path: &str) -> Option<Vec<OpenPath>> {
        let mut open = self.used(path);
        for path in open.iter_mut().flatten() {
            path.whole = true;
        }
        open
    }

    /// Looks at the home `days` from now, so that everything in it has aged.
    fn machine(&self, days: u64) -> Machine {
        let now = SystemTime::now() + Duration::from_secs(days * DAY);
        Machine {
            home: self.path.clone(),
            now: now.duration_since(UNIX_EPOCH).unwrap().as_secs() as i64,
            programs: self.programs.clone(),
            apps: self.apps.clone(),
            disk_used: None,
            full_access: false,
            open: self.open.clone(),
            ask_about_files: false,
            check_docker: false,
        }
    }

    fn report(&self, days: u64) -> Report {
        let machine = self.machine(days);
        let tree = scan(&self.path, &scan_options(&self.path)).unwrap();
        analyse(&tree, &machine, &Catalog::built_in().unwrap())
    }

    fn git(&self, dir: &str, args: &[&str]) {
        let out = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-C"])
            .arg(self.path.join(dir))
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    /// A pushed repository with a clean linked worktree in `.codex/worktrees/task`.
    fn with_worktree() -> Self {
        let home = Self::new();
        fs::create_dir_all(home.path.join("remote")).unwrap();
        home.git("remote", &["init", "-q", "--bare"]);
        home.write("code/app/main.py", 10);
        fs::write(
            home.path.join("code/app/.gitignore"),
            "node_modules\n.env\nmedia/\n",
        )
        .unwrap();
        home.git("code/app", &["init", "-q", "-b", "main"]);
        home.git("code/app", &["add", "."]);
        home.git("code/app", &["commit", "-qm", "start"]);
        home.git("code/app", &["remote", "add", "origin", "../../remote"]);
        home.git("code/app", &["push", "-q", "origin", "main"]);
        home.git(
            "code/app",
            &[
                "worktree",
                "add",
                "-q",
                "--detach",
                "../../.codex/worktrees/task",
            ],
        );
        home.write(".codex/worktrees/task/node_modules/lib.js", 2_000_000);
        home
    }
}

fn only(report: &Report, kind: Kind) -> &Candidate {
    let found: Vec<_> = report
        .candidates
        .iter()
        .filter(|c| c.kind == kind)
        .collect();
    assert_eq!(found.len(), 1, "{:#?}", report.candidates);
    found[0]
}

fn holds(candidate: &Candidate) -> &[Hold] {
    match &candidate.verdict {
        Verdict::Keep { holds } => holds,
        other => panic!("expected keep, got {other:?}"),
    }
}

fn doubts(candidate: &Candidate) -> &[Doubt] {
    match &candidate.verdict {
        Verdict::Decide { doubts } => doubts,
        other => panic!("expected decide, got {other:?}"),
    }
}

const TASK: &str = ".codex/worktrees/task";

#[test]
fn a_clean_pushed_old_worktree_is_safe() {
    let report = Home::with_worktree().report(5);
    let found = only(&report, Kind::Worktree);
    assert_eq!(found.name, "task");
    assert_eq!(found.verdict, Verdict::Safe { save_first: vec![] });
    assert!(found.allocated >= 2_000_000);
}

#[test]
fn ignored_files_that_exist_only_here_must_be_saved_and_free_nothing() {
    let home = Home::with_worktree();
    home.write(".codex/worktrees/task/.env", 20);
    home.write(".codex/worktrees/task/media/film.mov", 3_000_000);
    let report = home.report(5);
    let found = only(&report, Kind::Worktree);
    let Verdict::Safe { save_first } = &found.verdict else {
        panic!("{:?}", found.verdict)
    };
    let mut saved = save_first.clone();
    saved.sort();
    assert_eq!(saved, [PathBuf::from(".env"), "media/".into()]);
    assert!(
        (2_000_000..2_900_000).contains(&found.allocated),
        "{}",
        found.allocated
    );
}

#[test]
fn an_untracked_file_blocks_even_when_git_settings_hide_it() {
    let home = Home::with_worktree();
    home.git("code/app", &["config", "status.showUntrackedFiles", "no"]);
    home.write(".codex/worktrees/task/notes.txt", 5);
    assert_eq!(
        holds(only(&home.report(5), Kind::Worktree)),
        [Hold::UnsavedChanges { files: 1 }]
    );
}

#[test]
fn commits_that_are_not_on_a_server_are_noticed() {
    let home = Home::with_worktree();
    home.write(".codex/worktrees/task/new.py", 5);
    home.git(TASK, &["add", "."]);
    home.git(TASK, &["commit", "-qm", "only here"]);
    assert_eq!(
        holds(only(&home.report(5), Kind::Worktree)),
        [Hold::CommitsOnlyHere]
    );

    home.git(TASK, &["switch", "-qc", "task"]);
    assert_eq!(
        doubts(only(&home.report(5), Kind::Worktree)),
        [Doubt::CommitsOnlyInLocalBranch]
    );
}

#[test]
fn edits_hidden_with_assume_unchanged_are_noticed() {
    let home = Home::with_worktree();
    home.git(TASK, &["update-index", "--assume-unchanged", "main.py"]);
    home.write(".codex/worktrees/task/main.py", 99);
    assert_eq!(
        doubts(only(&home.report(5), Kind::Worktree)),
        [Doubt::GitIgnoresChanges { files: 1 }]
    );
}

#[test]
fn recent_used_locked_and_broken_worktrees_are_not_safe() {
    let mut home = Home::with_worktree();
    assert_eq!(
        doubts(only(&home.report(0), Kind::Worktree)),
        [Doubt::ChangedRecently { days: 0 }]
    );

    home.open = None;
    assert_eq!(
        doubts(only(&home.report(5), Kind::Worktree)),
        [Doubt::UsageNotChecked]
    );

    home.open = home.used(".codex/worktrees/task/backend");
    assert_eq!(
        holds(only(&home.report(5), Kind::Worktree)),
        [Hold::InUse {
            by: vec!["node".into()]
        }]
    );

    home.open = Some(vec![]);
    home.git(
        "code/app",
        &["worktree", "lock", "../../.codex/worktrees/task"],
    );
    assert_eq!(
        holds(only(&home.report(5), Kind::Worktree)),
        [Hold::LockedWorktree]
    );

    home.git(
        "code/app",
        &["worktree", "unlock", "../../.codex/worktrees/task"],
    );
    fs::rename(home.path.join("code/app"), home.path.join("code/moved")).unwrap();
    assert_eq!(
        doubts(only(&home.report(5), Kind::Worktree)),
        [Doubt::GitCheckFailed]
    );
}

#[test]
fn git_entries_of_deleted_worktrees_are_listed() {
    let home = Home::with_worktree();
    assert!(home.report(5).dead_worktrees.is_empty());
    fs::remove_dir_all(home.path.join(TASK)).unwrap();
    let dead = home.report(5).dead_worktrees;
    assert_eq!(dead.len(), 1);
    assert_eq!(dead[0].missing, [home.path.join(TASK)]);
}

#[test]
fn a_cache_is_safe_only_while_no_program_uses_it() {
    let mut home = Home::new();
    home.write(".cache/uv/archive/lib.so", 12_000_000);
    assert_eq!(
        only(&home.report(0), Kind::Known).verdict,
        Verdict::Safe { save_first: vec![] }
    );
    home.open = home.used(".cache/uv/archive/lib.so");
    assert_eq!(
        holds(only(&home.report(0), Kind::Known)),
        [Hold::InUse {
            by: vec!["node".into()]
        }]
    );
}

#[test]
fn dependencies_are_offered_only_for_old_projects() {
    let home = Home::new();
    home.write("code/site/package.json", 5);
    home.write("code/site/package-lock.json", 5);
    home.write("code/site/node_modules/big.js", 60_000_000);
    let fresh = home.report(5);
    assert!(
        !fresh
            .candidates
            .iter()
            .any(|c| c.kind == Kind::ProjectDependencies)
    );
    assert_eq!(
        only(&home.report(30), Kind::ProjectDependencies).verdict,
        Verdict::Safe { save_first: vec![] }
    );

    fs::remove_file(home.path.join("code/site/package-lock.json")).unwrap();
    assert_eq!(
        doubts(only(&home.report(30), Kind::ProjectDependencies)),
        [Doubt::CannotBeRestored]
    );
}

#[test]
fn everything_inside_a_folder_mounted_in_a_container_is_in_use() {
    let mut home = Home::new();
    home.write("code/site/package.json", 100);
    home.write("code/site/pnpm-lock.yaml", 100);
    home.write("code/site/node_modules/big.js", 60_000_000);
    let verdict = |home: &Home| {
        let report = home.report(40);
        only(&report, Kind::ProjectDependencies).verdict.clone()
    };
    // A program that only works in the project does not need them.
    home.open = home.used("code/site");
    assert_eq!(verdict(&home), Verdict::Safe { save_first: vec![] });
    home.open = home.mounted("code/site");
    let by = vec!["node".into()];
    let holds = vec![Hold::InUse { by }];
    assert_eq!(verdict(&home), Verdict::Keep { holds });
    home.open = home.mounted("code/other");
    assert_eq!(verdict(&home), Verdict::Safe { save_first: vec![] });
}

#[test]
fn dependencies_of_programs_are_not_offered() {
    let home = Home::new();
    for place in ["snap/editor/12", ".local/share/editor", "Library/Editor"] {
        home.write(&format!("{place}/package-lock.json"), 5);
        home.write(&format!("{place}/node_modules/big.js"), 60_000_000);
    }
    let report = home.report(30);
    assert!(
        !report
            .candidates
            .iter()
            .any(|c| c.kind == Kind::ProjectDependencies)
    );
}

#[test]
fn dependencies_committed_to_git_stay() {
    let home = Home::new();
    home.write("site/package-lock.json", 5);
    home.write("site/node_modules/big.js", 60_000_000);
    home.git("site", &["init", "-q"]);
    home.git("site", &["add", "-f", "."]);
    assert_eq!(
        holds(only(&home.report(30), Kind::ProjectDependencies)),
        [Hold::TrackedByGit]
    );
}

#[test]
fn a_dot_folder_without_a_program_is_a_question_and_protected_ones_are_not_shown() {
    let mut home = Home::new();
    home.write(".ghost/data", 2_000_000);
    home.write(".ghost/auth.json", 10);
    home.write(".ssh/huge", 2_000_000);
    let report = home.report(0);
    let found = only(&report, Kind::Orphan);
    assert_eq!(found.name, ".ghost");
    assert_eq!(
        doubts(found),
        [
            Doubt::OwnerNotFound,
            Doubt::MayHoldSecrets { files: 1 },
            Doubt::CannotBeRestored
        ]
    );

    home.programs.insert("ghost".into());
    let report = home.report(0);
    assert!(!report.candidates.iter().any(|c| c.kind == Kind::Orphan));
}

#[test]
fn an_outer_folder_does_not_count_inner_candidates_again() {
    let home = Home::new();
    home.write(".ghost/data", 2_000_000);
    home.write(".gradle/caches/jar", 20_000_000);
    home.write(".gradle/other", 3_000_000);
    let report = home.report(0);
    let gradle: Vec<_> = report
        .candidates
        .iter()
        .filter(|c| c.path().is_some_and(|p| has(p, ".gradle")))
        .collect();
    assert_eq!(gradle.len(), 2);
    let total: u64 = gradle.iter().map(|c| c.allocated).sum();
    assert!((23_000_000..24_000_000).contains(&total), "{total}");
}

fn has(path: &Path, name: &str) -> bool {
    path.components().any(|c| c.as_os_str() == name)
}

#[test]
fn safe_candidates_say_how_much_space_is_certain_to_come_back() {
    let home = Home::new();
    home.write(".npm/_cacache/own", 12_000_000);
    home.write(".npm/_cacache/linked", 5_000_000);
    fs::hard_link(
        home.path.join(".npm/_cacache/linked"),
        home.path.join("copy"),
    )
    .unwrap();
    let report = home.report(0);
    let exclusive = only(&report, Kind::Known).exclusive;
    if !freespace_scan::knows_shared_space(&home.path) {
        // Nothing is promised where sharing is not known, such as on Windows and Btrfs.
        assert_eq!(exclusive, None);
        return;
    }
    let exclusive = exclusive.unwrap();
    assert!((12_000_000..13_000_000).contains(&exclusive), "{exclusive}");
}

#[test]
fn big_files_inside_git_are_not_offered() {
    let home = Home::new();
    home.write("code/.git/objects/pack/a.pack", 500_000_001);
    home.write("film.mov", 500_000_001);
    assert_eq!(only(&home.report(0), Kind::Personal).name, "film.mov");
}

#[test]
fn a_similar_name_is_reported_instead_of_a_missing_owner() {
    let mut home = Home::new();
    home.apps.push(App {
        name: "Pi Roam".into(),
        path: "/Applications/Pi Roam.app".into(),
        id: None,
    });
    home.write("Library/Application Support/Pi/data", 21_000_000);
    assert_eq!(
        doubts(only(&home.report(0), Kind::Orphan))[0],
        Doubt::MayBelongToProgram {
            program: "Pi Roam".into()
        }
    );

    let home = Home::new();
    home.write("code/agenticos/.git/HEAD", 5);
    home.write("Library/Application Support/AgenticOS Dev/data", 21_000_000);
    assert_eq!(
        doubts(only(&home.report(0), Kind::Orphan))[0],
        Doubt::MayBelongToProject {
            path: home.path.join("code/agenticos")
        }
    );
}

#[test]
fn a_worktree_with_another_worktree_inside_is_not_safe() {
    let home = Home::with_worktree();
    home.git(TASK, &["worktree", "add", "-q", "--detach", "media/inner"]);
    let report = home.report(5);
    let outer = report.candidates.iter().find(|c| c.name == "task").unwrap();
    assert_eq!(doubts(outer), [Doubt::HoldsRepository]);
}

#[test]
fn every_byte_belongs_to_exactly_one_candidate() {
    let home = Home::new();
    home.write("Desktop/wakacje/film.mov", 150_000_000);
    home.write("Desktop/notatka.txt", 3_000_000);
    home.write(".npm/_cacache/blob", 12_000_000);
    home.write("Library/Application Support/Edytor/data", 60_000_000);
    home.write("Library/Logs/log", 2_000_000);
    home.write("code/site/main.py", 4_000_000);
    let tree = scan(&home.path, &scan_options(&home.path)).unwrap();
    let report = home.report(0);
    let sum: u64 = report.candidates.iter().map(|c| c.allocated).sum();
    assert_eq!(sum, tree.total().allocated);
}

#[test]
fn personal_folders_are_grouped_by_what_fills_them() {
    let home = Home::new();
    home.write("Desktop/wakacje/a/film.MOV", 110_000_000);
    home.write("Desktop/wakacje/a/opis.txt", 20_000_000);
    home.write("Desktop/mix/film.mov", 50_000_000);
    home.write("Desktop/mix/baza.bin", 60_000_000);
    home.write("Downloads/program.dmg", 110_000_000);
    let report = home.report(0);
    let topic = |name: &str| {
        let found = report.candidates.iter().find(|c| c.name == name);
        found.unwrap().topic
    };
    assert_eq!(topic("wakacje"), Some(Topic::Videos));
    assert_eq!(topic("mix"), None);
    assert_eq!(topic("program.dmg"), Some(Topic::Downloads));
}

#[test]
fn a_project_is_a_question_only_after_a_long_break() {
    let home = Home::new();
    home.write("code/shop/main.bin", 60_000_000);
    home.git("code/shop", &["init", "-q"]);
    assert_eq!(
        holds(only(&home.report(5), Kind::Project)),
        [Hold::UsedLately { days: 5 }]
    );
    assert_eq!(
        doubts(only(&home.report(200), Kind::Project)),
        [Doubt::NotUsedFor { days: 200 }, Doubt::CannotBeRestored]
    );
}

#[test]
fn a_program_nobody_opens_is_a_question() {
    let mut home = Home::new();
    home.write("Applications/Edytor.app/Contents/big", 60_000_000);
    home.apps.push(App {
        name: "Edytor".into(),
        path: home.path.join("Applications/Edytor.app"),
        id: Some("pl.test.edytor".into()),
    });
    home.write("Library/Preferences/pl.test.edytor.plist", 10);
    assert_eq!(
        doubts(only(&home.report(200), Kind::Program)),
        [Doubt::NotUsedFor { days: 200 }]
    );
    assert_eq!(
        holds(only(&home.report(10), Kind::Program)),
        [Hold::UsedLately { days: 10 }]
    );
}

#[test]
fn programs_in_the_home_folder_are_programs() {
    let mut home = Home::new();
    home.write("Applications/Editor.app/Contents/data", 150_000_000);
    home.apps.push(App {
        name: "Editor".into(),
        path: home.path.join("Applications/Editor.app"),
        id: None,
    });
    let report = home.report(0);
    assert_eq!(only(&report, Kind::Program).name, "Editor");
    assert!(!report.candidates.iter().any(|c| c.kind == Kind::Personal));
}

#[test]
fn every_place_of_a_known_cache_is_found() {
    let home = Home::new();
    home.write(".cache/composer/a", 12_000_000);
    home.write("Library/Caches/composer/a", 12_000_000);
    let report = home.report(0);
    let found = report.candidates.iter().filter(|c| c.kind == Kind::Known);
    assert_eq!(found.count(), 2, "{:#?}", report.candidates);
}

#[test]
fn stores_with_their_own_tidying_up_are_never_offered() {
    let home = Home::new();
    home.write(
        ".local/share/containers/storage/volumes/db/data",
        30_000_000,
    );
    home.write(".lima/default/disk", 30_000_000);
    home.write(".var/app/org.gimp.GIMP/data", 60_000_000);
    let report = home.report(400);
    let named = |name: &str| report.candidates.iter().find(|c| c.name == name).unwrap();
    for (name, program) in [
        ("Podman images and volumes", "Podman"),
        ("Lima virtual machines", "Lima"),
    ] {
        assert_eq!(
            holds(named(name)),
            [Hold::BelongsToProgram {
                program: program.into()
            }]
        );
    }
    // The program is gone, but its documents may be the only copy.
    assert_eq!(
        doubts(named("org.gimp.GIMP")),
        [Doubt::OwnerNotFound, Doubt::CannotBeRestored]
    );
    let all = report.candidates.iter();
    assert!(!all.clone().any(|c| c.name == ".var" || c.name == ".local"));
    assert!(
        !all.clone()
            .any(|c| matches!(c.verdict, Verdict::Safe { .. }))
    );
}

#[test]
fn data_of_an_installed_flatpak_program_stays() {
    let mut home = Home::new();
    home.write(".var/app/org.gimp.GIMP/data", 60_000_000);
    home.write("snap/firefox/common/profile", 160_000_000);
    home.programs.insert("orggimpgimp".into());
    let report = home.report(400);
    for name in ["org.gimp.GIMP", "firefox"] {
        let found = report.candidates.iter().find(|c| c.name == name).unwrap();
        assert_eq!(found.kind, Kind::AppData, "{name}");
    }
    assert!(!report.candidates.iter().any(|c| c.kind == Kind::Personal));
}

#[test]
fn places_with_names_in_another_language_are_the_users_own() {
    let home = Home::new();
    fs::create_dir_all(home.path.join(".config")).unwrap();
    let settings = "XDG_DOWNLOAD_DIR=\"$HOME/Pobrane\"\n";
    fs::write(home.path.join(".config/user-dirs.dirs"), settings).unwrap();
    home.write("Pobrane/film/part", 120_000_000);
    let report = home.report(0);
    let found = only(&report, Kind::Personal);
    assert_eq!(
        (found.name.as_str(), found.topic),
        ("film", Some(Topic::Downloads))
    );
}

#[test]
fn an_environment_inside_a_cache_is_a_question() {
    let home = Home::new();
    home.write(".cache/pypoetry/virtualenvs/app/lib.py", 30_000_000);
    let report = home.report(400);
    let found = only(&report, Kind::Known);
    assert_eq!(found.name, "Poetry environments");
    assert!(matches!(doubts(found), [Doubt::Costly { .. }]));
}

#[cfg(unix)]
#[test]
fn a_cache_that_environments_are_linked_to_is_a_question() {
    let home = Home::new();
    home.write(".cache/uv/archive/blob", 12_000_000);
    let env = home.path.join("code/app/.venv");
    let package = env.join("lib/python3.13/site-packages/x-1.dist-info");
    fs::create_dir_all(&package).unwrap();
    fs::write(env.join("pyvenv.cfg"), "").unwrap();
    let metadata = package.join("METADATA");
    fs::write(&metadata, "").unwrap();
    assert!(matches!(
        only(&home.report(0), Kind::Known).verdict,
        Verdict::Safe { .. }
    ));

    fs::remove_file(&metadata).unwrap();
    std::os::unix::fs::symlink(home.path.join(".cache/uv/archive/blob"), &metadata).unwrap();
    let report = home.report(0);
    let found = only(&report, Kind::Known);
    assert!(matches!(doubts(found), [Doubt::Costly { .. }]));
    // The second look reads only the cache, and must not forget what the scan saw.
    let again = freespace_rules::recheck(
        found,
        &home.machine(0),
        &freespace_rules::Catalog::built_in().unwrap(),
    );
    assert!(matches!(
        again.unwrap().unwrap().verdict,
        Verdict::Decide { .. }
    ));
}

#[test]
fn data_of_windows_programs_is_told_apart() {
    let home = Home::new();
    home.write("AppData/Local/Spotify/data", 160_000_000);
    home.write("AppData/Roaming/Slack/data", 160_000_000);
    let report = home.report(0);
    for name in ["Spotify", "Slack"] {
        let found = report.candidates.iter().find(|c| c.name == name).unwrap();
        assert_eq!(found.kind, Kind::AppData, "{name}");
    }
}
