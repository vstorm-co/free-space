#![allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.

use std::{fs, path::Path, sync::Arc};

#[cfg(unix)]
use freespace_scan::SkipReason;
use freespace_scan::{Exclusive, Markers, ScanOptions, scan};

fn write(path: &Path, bytes: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![7; bytes]).unwrap();
}

#[test]
fn adds_up_nested_directories_and_finds_markers() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("a/b/big"), 100_000);
    write(&dir.path().join("a/.env"), 10);
    write(&dir.path().join("a/.env.example"), 10);
    write(&dir.path().join("a/.git/HEAD"), 10);

    let tree = scan(dir.path(), &ScanOptions::default()).unwrap();
    let a = tree.dir(tree.find(&tree.root().join("a")).unwrap());
    assert!(a.allocated >= 100_000);
    assert_eq!(a.allocated, tree.total().allocated);
    assert_eq!((a.files, a.secrets), (4, 1));
    assert!(a.markers.has(Markers::GIT_DIR) && !a.markers.has(Markers::GIT_FILE));
    let b = tree.find(&tree.root().join("a/b")).unwrap();
    assert_eq!(tree.path(b), tree.root().join("a/b"));
}

#[cfg(unix)]
#[test]
fn does_not_follow_symlinks() {
    let outside = tempfile::tempdir().unwrap();
    write(&outside.path().join("huge"), 5_000_000);
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
    let tree = scan(dir.path(), &ScanOptions::default()).unwrap();
    assert!(tree.total().allocated < 100_000);
}

#[test]
fn counts_a_hard_linked_file_once_and_never_promises_its_space() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("one/file"), 1_000_000);
    fs::create_dir(dir.path().join("two")).unwrap();
    fs::hard_link(dir.path().join("one/file"), dir.path().join("two/file")).unwrap();
    let total = scan(
        dir.path(),
        &ScanOptions {
            exclusive: Exclusive::Everywhere,
            ..Default::default()
        },
    )
    .unwrap()
    .total()
    .clone();
    assert!(
        (1_000_000..1_100_000).contains(&total.allocated),
        "{}",
        total.allocated
    );
    assert_eq!(total.exclusive, Some(0));
}

#[cfg(target_os = "macos")]
#[test]
fn a_clone_gives_back_no_space_on_its_own() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("original"), 4_000_000);
    let status = std::process::Command::new("cp")
        .arg("-c")
        .args([dir.path().join("original"), dir.path().join("clone")])
        .status()
        .unwrap();
    assert!(status.success());
    let total = scan(
        dir.path(),
        &ScanOptions {
            exclusive: Exclusive::Everywhere,
            ..Default::default()
        },
    )
    .unwrap()
    .total()
    .clone();
    assert!(total.allocated >= 8_000_000);
    assert!(
        total.exclusive.unwrap() < 1_000_000,
        "{:?}",
        total.exclusive
    );
}

#[cfg(unix)]
#[test]
fn reports_what_it_could_not_or_must_not_read() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("private/x"), 10);
    write(&dir.path().join("closed/x"), 10);
    let root = dunce::canonicalize(dir.path()).unwrap();
    fs::set_permissions(root.join("closed"), fs::Permissions::from_mode(0o000)).unwrap();
    let options = ScanOptions {
        exclude: vec![root.join("private")],
        ..Default::default()
    };
    let tree = scan(&root, &options).unwrap();
    fs::set_permissions(root.join("closed"), fs::Permissions::from_mode(0o755)).unwrap();

    let mut reasons: Vec<_> = tree
        .skipped
        .iter()
        .map(|s| (s.path.clone(), s.reason))
        .collect();
    reasons.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        reasons,
        [
            (
                root.join("closed"),
                SkipReason::Unreadable(std::io::ErrorKind::PermissionDenied)
            ),
            (root.join("private"), SkipReason::Excluded),
        ]
    );
    assert!(tree.total().incomplete);
}

#[test]
fn progress_ends_at_the_totals() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("a")).unwrap();
    fs::write(dir.path().join("a/one"), [1; 9000]).unwrap();
    fs::write(dir.path().join("two"), [1; 9000]).unwrap();
    let progress = freespace_scan::Progress::default();
    let tree = freespace_scan::scan_with(dir.path(), &ScanOptions::default(), &progress).unwrap();
    assert_eq!(progress.files(), 2);
    assert_eq!(progress.bytes(), tree.total().allocated);
}

#[cfg(target_os = "macos")]
#[test]
fn a_partly_changed_clone_is_measured_exactly() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("original"), 8_000_000);
    let clone = dir.path().join("clone");
    let status = std::process::Command::new("cp")
        .arg("-c")
        .args([&dir.path().join("original"), &clone])
        .status()
        .unwrap();
    assert!(status.success());
    let mut file = fs::OpenOptions::new().write(true).open(&clone).unwrap();
    file.write_all(&vec![9; 2_000_000]).unwrap();
    file.sync_all().unwrap();
    write(&dir.path().join("own"), 1_000_000);

    let options = ScanOptions {
        exclusive: Exclusive::Everywhere,
        ..Default::default()
    };
    let tree = scan(dir.path(), &options).unwrap();
    let certain = tree.total().exclusive.unwrap();
    // The changed part exists in both files, so each has 2 MB of its own.
    assert!((4_900_000..5_300_000).contains(&certain), "{certain}");
}

#[test]
fn shared_space_is_measured_only_where_asked() {
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("cache/deep/file"), 10_000);
    write(&dir.path().join("project/node_modules/a/file"), 10_000);
    write(&dir.path().join("project/src/file"), 10_000);
    write(&dir.path().join("worktree/.git"), 10);
    write(&dir.path().join("worktree/src/file"), 10_000);

    let root = dunce::canonicalize(dir.path()).unwrap();
    let options = ScanOptions {
        exclusive: Exclusive::In(Arc::new(|path| {
            path.ends_with("cache") || path.ends_with("node_modules")
        })),
        ..Default::default()
    };
    let tree = scan(&root, &options).unwrap();
    let measured = |path: &str| {
        let id = tree.find(&root.join(path)).unwrap();
        tree.dir(id).exclusive.is_some()
    };
    assert!(measured("cache") && measured("cache/deep"));
    assert!(measured("project/node_modules/a") && measured("worktree/src"));
    assert!(!measured("project") && !measured("project/src") && !measured(""));
}

#[test]
fn the_disk_has_a_size() {
    let dir = tempfile::tempdir().unwrap();
    let space = freespace_scan::space(dir.path()).unwrap();
    assert!(space.total > 0 && space.free <= space.total);
    assert!(freespace_scan::space(&dir.path().join("missing")).is_err());
}

#[cfg(windows)]
#[test]
fn mount_points_are_not_entered_and_compressed_files_count_as_they_are() {
    let run = |program: &str, args: &[&std::ffi::OsStr]| {
        let done = std::process::Command::new(program)
            .args(args)
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
    };
    let outside = tempfile::tempdir().unwrap();
    write(&outside.path().join("huge"), 5_000_000);
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("link");
    run(
        "cmd",
        &[
            "/c".as_ref(),
            "mklink".as_ref(),
            "/J".as_ref(),
            link.as_ref(),
            outside.path().as_ref(),
        ],
    );
    let packed = dir.path().join("packed");
    write(&packed, 4_000_000);
    run("compact", &["/c".as_ref(), packed.as_ref()]);
    for i in 0..3000 {
        fs::write(dir.path().join(format!("plik-ż-{i}")), "x").unwrap();
    }
    let tree = scan(dir.path(), &ScanOptions::default()).unwrap();
    assert!(tree.find(&tree.root().join("link")).is_none());
    assert!(
        tree.total().allocated < 2_000_000,
        "{}",
        tree.total().allocated
    );
    assert_eq!(tree.total().files, 3002);
}
