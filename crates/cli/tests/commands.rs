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
