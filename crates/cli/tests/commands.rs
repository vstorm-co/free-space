//! The built program in a temporary home.
#![allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.

use std::{fs, process::Command};

#[test]
fn json_describes_a_home_and_leaves_it_untouched() {
    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join(".npm/_cacache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("blob"), vec![1; 12_000_000]).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_freespace"))
        .args(["scan", "--json", "--no-docker", "--home"])
        .arg(home.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["schema"], 1);
    assert_eq!(json["candidates"][0]["name"], "npm packages");
    assert_eq!(json["docker"], "skipped");
    assert_eq!(fs::metadata(cache.join("blob")).unwrap().len(), 12_000_000);
}

#[test]
fn a_missing_home_is_an_error() {
    let out = Command::new(env!("CARGO_BIN_EXE_freespace"))
        .args(["scan", "--home", "/nie/ma/takiego"])
        .output()
        .unwrap();
    assert!(!out.status.success());
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn run(home: &std::path::Path, args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_freespace"))
        .args(args)
        .arg("--home")
        .arg(home)
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.success(), String::from_utf8(text).unwrap())
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn clean_removes_only_what_was_named_and_history_shows_it() {
    let home = tempfile::tempdir().unwrap();
    for cache in [".npm/_cacache", ".bun/install/cache", ".ghost"] {
        fs::create_dir_all(home.path().join(cache)).unwrap();
        fs::write(home.path().join(cache).join("blob"), vec![1; 12_000_000]).unwrap();
    }
    let npm = home.path().join(".npm/_cacache");
    let npm = npm.to_str().unwrap();
    let ghost = home.path().join(".ghost");

    // No terminal to confirm in, and a folder that needs the user's decision.
    let (ok, text) = run(home.path(), &["clean", "--no-docker", npm]);
    assert!(!ok && text.contains("--yes"), "{text}");
    let (ok, text) = run(
        home.path(),
        &[
            "clean",
            "--no-docker",
            "--yes",
            npm,
            ghost.to_str().unwrap(),
        ],
    );
    assert!(!ok && text.contains("is not on the list"), "{text}");
    assert!(fs::exists(npm).unwrap() && ghost.exists());

    let (ok, text) = run(home.path(), &["clean", "--no-docker", "--yes", npm]);
    assert!(ok, "{text}");
    assert!(!fs::exists(npm).unwrap());
    assert!(ghost.exists() && home.path().join(".bun/install/cache/blob").exists());

    let (ok, text) = run(home.path(), &["history"]);
    assert!(
        ok && text.contains("npm packages") && !text.contains("Bun"),
        "{text}"
    );
}

/// Run with the real containers of `crates/rules/tests/containers.rs`.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "starts containers"]
fn nothing_is_safe_while_a_container_runs_and_docker_does_not_answer() {
    let home = tempfile::tempdir().unwrap();
    let cache = home.path().join(".npm/_cacache");
    fs::create_dir_all(&cache).unwrap();
    fs::write(cache.join("blob"), vec![1; 12_000_000]).unwrap();
    let docker = |args: &[&str]| {
        let out = Command::new("docker").args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let verdict = |address: Option<&str>| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_freespace"));
        command.args(["scan", "--json", "--home"]).arg(home.path());
        if let Some(address) = address {
            command.env("DOCKER_HOST", address);
        }
        let json: serde_json::Value =
            serde_json::from_slice(&command.output().unwrap().stdout).unwrap();
        let mut found = json["candidates"].as_array().unwrap().iter();
        let cache = found.find(|c| c["name"] == "npm packages").unwrap();
        cache["verdict"].as_str().unwrap().to_owned()
    };

    let id = docker(&["run", "--detach", "alpine", "sleep", "300"]);
    let answers = verdict(None);
    let silent = verdict(Some("unix:///nonexistent.sock"));
    docker(&["rm", "--force", &id]);
    assert_eq!((answers.as_str(), silent.as_str()), ("safe", "decide"));
}

/// Reads the real computer, so it prints only sums and no names from the home folder.
#[cfg(any(windows, target_os = "linux"))]
#[test]
#[ignore = "scans the whole disk"]
fn the_whole_disk_adds_up_and_only_the_home_folder_is_offered() {
    let start = std::time::Instant::now();
    let out = Command::new(env!("CARGO_BIN_EXE_freespace"))
        .args(["scan", "--json", "--no-docker"])
        .output()
        .unwrap();
    let took = start.elapsed();
    assert!(out.status.success());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let home = std::path::Path::new(json["home"].as_str().unwrap());
    let number = |value: &serde_json::Value| value.as_u64().unwrap();
    let used = number(&json["disk"]["total"]) - number(&json["disk"]["free"]);

    let (mut sum, mut outside) = (0, vec![]);
    for candidate in json["candidates"].as_array().unwrap() {
        let size = number(&candidate["allocated"]);
        sum += size;
        let Some(path) = candidate["location"]["path"].as_str() else {
            continue;
        };
        if !std::path::Path::new(path).starts_with(home) {
            assert_eq!(candidate["verdict"], "keep", "{path}");
            println!("{:>6} MB  {path}", size / 1_000_000);
            outside.push(path);
        }
    }
    println!(
        "{} files in {took:?}, used {} MB, listed {} MB, no access to {} folders",
        json["scanned_files"],
        used / 1_000_000,
        sum / 1_000_000,
        json["unreadable"].as_array().unwrap().len()
    );
    let programs = if cfg!(windows) {
        r"C:\Program Files"
    } else {
        "/usr"
    };
    assert!(outside.contains(&programs));
    // Files change during the scan, and hard links on Windows count more than once.
    assert!(sum.abs_diff(used) < used / 20, "listed {sum}, used {used}");
}
