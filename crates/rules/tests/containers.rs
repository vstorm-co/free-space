//! Real containers, which only Linux shows among its processes. Left out of the usual tests,
//! because they start containers, need Docker and, for Podman, `sudo`:
//! `cargo test -p freespace-rules --test containers -- --ignored`.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.

use std::{
    fs,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, MutexGuard, PoisonError},
};

use freespace_rules::{Catalog, Kind, Machine, analyse, scan_options};
use freespace_scan::scan;
use freespace_verdict::{Usage, Verdict};

const IMAGE: &str = "docker.io/library/alpine@sha256:deacde40308b959536d03736c06b3d40e090189155a25fe244ec5c606cf9dc2e";

/// A container changes the answer for other tests, so they take turns.
static TURN: Mutex<()> = Mutex::new(());

struct Home {
    _turn: MutexGuard<'static, ()>,
    _temp: tempfile::TempDir,
    path: PathBuf,
}

impl Home {
    fn new() -> Self {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let temp = tempfile::tempdir().unwrap();
        let path = dunce::canonicalize(temp.path()).unwrap();
        fs::create_dir_all(path.join("shop/node_modules/react")).unwrap();
        fs::create_dir_all(path.join(".cache/uv")).unwrap();
        fs::write(path.join(".cache/uv/blob"), vec![1; 12_000_000]).unwrap();
        Self {
            _turn: turn,
            _temp: temp,
            path,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.path.join(path)
    }

    fn usage(&self, path: &str) -> Usage {
        let machine = Machine::current(&self.path, true).unwrap();
        machine.usage(&self.at(path))
    }

    /// Verdict on the only known cache.
    fn cache(&self, check_docker: bool) -> Verdict {
        let machine = Machine::current(&self.path, check_docker).unwrap();
        let tree = scan(&self.path, &scan_options(&self.path)).unwrap();
        let report = analyse(&tree, &machine, &Catalog::built_in().unwrap());
        let mut found = report.candidates.into_iter();
        found.find(|c| c.kind == Kind::Known).unwrap().verdict
    }
}

fn run(command: &[&str]) -> String {
    let out = Command::new(command[0])
        .args(&command[1..])
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{command:?}: {error}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Works as root until it is dropped.
struct Container {
    engine: &'static [&'static str],
    id: String,
    name: String,
}

impl Container {
    fn start(engine: &'static [&'static str], options: &[&str]) -> Self {
        let id = run(&[
            engine,
            &["run", "--detach"],
            options,
            &[IMAGE, "sleep", "300"],
        ]
        .concat());
        let format = ["inspect", "--format", "{{.Name}}", &id];
        let name = run(&[engine, &format].concat());
        Self {
            engine,
            id,
            name: name.trim_start_matches('/').into(),
        }
    }

    fn docker(options: &[&str]) -> Self {
        Self::start(&["docker"], options)
    }

    fn with(source: &Path, options: &[&str]) -> Self {
        let mount = format!("{}:/work", source.display());
        Self::docker(&[options, &["--volume", &mount]].concat())
    }

    fn uses(&self) -> Usage {
        Usage::InUse {
            by: vec![self.name.clone()],
        }
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        run(&[self.engine, &["rm", "--force", "--volumes", &self.id]].concat());
    }
}

#[test]
#[ignore = "starts containers"]
fn a_container_holds_what_is_mounted_in_it_and_nothing_else() {
    let home = Home::new();
    let container = Container::with(&home.at("shop"), &[]);
    for path in ["shop", "shop/node_modules", "shop/node_modules/react", ""] {
        assert_eq!(home.usage(path), container.uses(), "{path}");
    }
    assert_eq!(home.usage(".cache/uv"), Usage::Idle);
    assert_eq!(home.cache(true), Verdict::Safe { save_first: vec![] });
    // Without Docker's word nobody knows whose container it is.
    assert!(matches!(home.cache(false), Verdict::Decide { .. }));
    drop(container);
    assert_eq!(home.usage("shop/node_modules"), Usage::Idle);
    assert_eq!(home.cache(false), Verdict::Safe { save_first: vec![] });
}

#[test]
#[ignore = "starts containers"]
fn a_mounted_folder_is_found_under_its_present_name() {
    let home = Home::new();
    symlink(home.at("shop"), home.at("link")).unwrap();
    let container = Container::with(&home.at("link"), &[]);
    assert_eq!(home.usage("shop/node_modules"), container.uses());
    // Removal sets a folder aside and asks again.
    fs::rename(home.at("shop"), home.at("aside")).unwrap();
    assert_eq!(home.usage("aside/node_modules"), container.uses());
}

#[test]
#[ignore = "starts containers"]
fn a_volume_made_of_a_folder_holds_it() {
    let home = Home::new();
    let device = format!("device={}", home.at("shop").display());
    let name = format!("free-space-test-{}", std::process::id());
    let create = ["docker", "volume", "create", "--opt", "type=none"];
    run(&[&create[..], &["--opt", "o=bind", "--opt", &device, &name]].concat());
    let container = Container::docker(&["--volume", &format!("{name}:/work")]);
    let usage = home.usage("shop/node_modules");
    let expected = container.uses();
    drop(container);
    run(&["docker", "volume", "rm", &name]);
    assert_eq!(usage, expected);
}

#[test]
#[ignore = "starts containers"]
fn a_container_that_shares_process_numbers_is_noticed() {
    let home = Home::new();
    let container = Container::with(&home.at("shop"), &["--pid=host"]);
    assert_eq!(home.usage("shop/node_modules"), container.uses());
    assert_eq!(home.usage(".cache/uv"), Usage::Idle);
}

#[test]
#[ignore = "starts containers"]
fn a_container_of_another_engine_leaves_usage_unknown() {
    let home = Home::new();
    let _known = Container::docker(&[]);
    assert_eq!(home.usage(".cache/uv"), Usage::Idle);
    let podman = Container::start(&["sudo", "podman"], &[]);
    assert_eq!(home.usage(".cache/uv"), Usage::NotChecked);
    drop(podman);
    assert_eq!(home.usage(".cache/uv"), Usage::Idle);
}
