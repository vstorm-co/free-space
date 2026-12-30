//! Deleting volumes and images, with a script that answers instead of Docker.
#![cfg(unix)]

use std::{
    collections::HashSet, env, fs, os::unix::fs::PermissionsExt, path::Path, process::Command,
};

use freespace_clean::{Cleaner, Refusal, Stage, can_erase, history};
use freespace_rules::{Candidate, Catalog, Machine, Scratch, analyse};
use freespace_scan::{ScanOptions, scan};
use freespace_verdict::{Hold, Verdict};

const SCRIPT: &str = r#"#!/bin/sh
cd "$(dirname "$0")" || exit 1
case "$1 $2 $3" in
  "context inspect "*) echo unix:///made-up.sock ;;
  "system df --verbose") cat details ;;
  "system df "*) echo '{"Type":"Build Cache","Reclaimable":"0B"}' ;;
  "volume inspect "*) echo '[]' ;;
  "volume rm "* | "image rm "*) echo "$*" >> asked; exit "$(cat code)" ;;
  *) exit 9 ;;
esac
"#;

fn details(shop: &str, container: &str) -> String {
    format!(
        r#"{{"Images":[{{"ID":"sha256:aa","Repository":"redis","Tag":"7","CreatedAt":"2026-11-01 03:25:10 +0100 CET","UniqueSize":"50MB"}}],
        "Containers":[{{"ID":"c1","Names":"old","Image":"none","CreatedAt":"2026-11-01 03:25:10 +0100 CET","State":"exited","Mounts":"kept","Size":"0B"}}{container}],
        "Volumes":[{{"Name":"shop_postgres","Labels":"","Links":"0","Size":"{shop}"}},
          {{"Name":"kept","Labels":"","Links":"1","Size":"30MB"}}]}}"#
    )
}

/// Runs the test below in a process of its own, where `docker` is the script.
#[test]
fn volumes_and_images_go_only_unchanged_and_unused() {
    let bin = tempfile::tempdir().unwrap();
    let docker = bin.path().join("docker");
    fs::write(&docker, SCRIPT).unwrap();
    fs::set_permissions(&docker, fs::Permissions::from_mode(0o755)).unwrap();
    let path = env::join_paths(
        std::iter::once(bin.path().to_path_buf())
            .chain(env::split_paths(&env::var_os("PATH").unwrap())),
    )
    .unwrap();
    let out = Command::new(env::current_exe().unwrap())
        .args(["--exact", "with_the_script", "--ignored", "--nocapture"])
        .env("PATH", path)
        .env("MADE_UP_DOCKER", bin.path())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && said.contains("1 passed"),
        "{}{}",
        said,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[ignore = "started by the test above, never against the real Docker"]
fn with_the_script() {
    // Without the script this would talk to the real Docker.
    let Some(bin) = env::var_os("MADE_UP_DOCKER") else {
        return;
    };
    let bin = Path::new(&bin);
    let set = |file: &str, text: &str| fs::write(bin.join(file), text).unwrap();
    let asked = || fs::read_to_string(bin.join("asked")).unwrap_or_default();
    set("details", &details("2GB", ""));
    set("code", "0");

    let home = tempfile::tempdir().unwrap();
    let home = dunce::canonicalize(home.path()).unwrap();
    fs::create_dir_all(&home).unwrap();
    let machine = Machine {
        home: home.clone(),
        now: 1_798_000_000,
        programs: HashSet::from(["docker".to_owned()]),
        apps: vec![],
        open: Some(vec![]),
        ask_about_files: false,
        check_docker: true,
        disk_used: None,
        full_access: false,
        scratch: Scratch::default(),
    };
    let catalog = Catalog::built_in().unwrap();
    let tree = scan(&home, &ScanOptions::default()).unwrap();
    let report = analyse(&tree, &machine, &catalog);
    let find =
        |name: &str| -> &Candidate { report.candidates.iter().find(|c| c.name == name).unwrap() };
    let (shop, kept, redis) = (find("shop_postgres"), find("kept"), find("redis:7"));
    // The stopped container still needs it.
    assert!(can_erase(shop) && can_erase(redis) && !can_erase(kept));

    let (mut cleaner, _) = Cleaner::open(&home).unwrap();
    let mut erase = |candidate: &Candidate| cleaner.erase(candidate, &machine, &catalog);
    assert!(matches!(erase(kept), Err(Refusal::UnexpectedPlace)));

    // Something was written to it since the scan.
    set("details", &details("2.1GB", ""));
    assert!(matches!(erase(shop), Err(Refusal::Gone)));

    let running = r#",{"ID":"c2","Names":"db","Image":"none","CreatedAt":"2026-11-01 03:25:10 +0100 CET","State":"running","Mounts":"shop_postgres","Size":"0B"}"#;
    set("details", &details("2GB", running));
    let Err(Refusal::NoLongerSafe(Verdict::Keep { holds })) = erase(shop) else {
        panic!("a container uses it now");
    };
    assert_eq!(
        holds,
        [Hold::InUse {
            by: vec!["db".into()]
        }]
    );
    assert_eq!(asked(), "");

    set("details", &details("2GB", ""));
    set("code", "1");
    assert!(matches!(erase(shop), Err(Refusal::UsedMeanwhile)));
    set("code", "0");
    erase(shop).unwrap();
    erase(redis).unwrap();
    assert_eq!(
        asked(),
        "volume rm -- shop_postgres\nvolume rm -- shop_postgres\nimage rm -- sha256:aa\n"
    );
    let stages: Vec<_> = history(&home).unwrap().iter().map(|r| r.stage).collect();
    assert_eq!(stages, [Stage::PutBack, Stage::Done, Stage::Done]);
}
