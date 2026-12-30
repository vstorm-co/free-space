//! One window's work with the core, without any dependency on the window itself.

use std::{
    fmt, io,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use freespace_clean::{
    Bin, Cleaner, Recovered, Refusal, Removed, Stage, can_discard, can_erase, settle,
};
use freespace_rules::{
    App, Candidate, Catalog, DeadWorktrees, DockerStatus, Kind, Machine, Phase, analyse_with,
    data_dir, scan_root,
};
use freespace_scan::{Progress, SkipReason, Space, scan_with, space};
use freespace_verdict::Verdict;
use serde::{Deserialize, Serialize};

const TICK: Duration = Duration::from_millis(80);
/// APFS gives space back shortly after a deletion returns.
const SETTLE: Duration = Duration::from_millis(1200);

pub(crate) struct Session {
    home: PathBuf,
    check_docker: bool,
    /// Held for the whole of a scan or removal, so that they never overlap.
    work: Mutex<()>,
    /// The last finished scan. Never held during work, so lookups do not wait.
    last: Mutex<Option<Scan>>,
    scans: AtomicU32,
    stop: AtomicBool,
    /// An item may be half way to being removed.
    removing: AtomicBool,
}

struct Scan {
    number: u32,
    /// When it began, in seconds since the Unix epoch.
    since: i64,
    candidates: Vec<Candidate>,
    apps: Vec<App>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub(crate) enum Failure {
    /// Another scan or removal is running, here or in another copy of the program.
    Busy,
    /// The page refers to a scan that has been replaced.
    Outdated,
    Other {
        message: String,
    },
}

impl Failure {
    pub(crate) fn other(error: impl fmt::Display) -> Self {
        Self::Other {
            message: error.to_string(),
        }
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::ResourceBusy => Self::Busy,
            _ => Self::other(error),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub(crate) enum ScanEvent {
    Walking { files: u64, bytes: u64 },
    Phase { phase: Phase },
}

#[derive(Debug, Serialize)]
pub(crate) struct ScanResult {
    pub scan: u32,
    pub home: PathBuf,
    pub disk: Space,
    pub files: u64,
    pub items: Vec<Item>,
    pub dead_worktrees: Vec<DeadWorktrees>,
    pub docker: DockerStatus,
    pub unreadable: usize,
    pub full_access: bool,
    pub recovered: Vec<RecoveredItem>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Item {
    pub id: usize,
    /// A single file, not a folder.
    pub file: bool,
    /// The user may move it to the Trash.
    pub trash: bool,
    /// The user may delete it for good, because it has no Trash.
    pub erase: bool,
    #[serde(flatten)]
    pub candidate: Candidate,
}

#[derive(Debug, Serialize)]
pub(crate) struct RecoveredItem {
    name: String,
    /// `None` when it could not be settled and waits for another try.
    stage: Option<Stage>,
}

impl From<Recovered> for RecoveredItem {
    fn from(recovered: Recovered) -> Self {
        Self {
            name: recovered.entry.name,
            stage: recovered.result.ok(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct Choice {
    pub scan: u32,
    pub ids: Vec<usize>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub(crate) enum CleanEvent {
    Started {
        id: usize,
    },
    Removed {
        id: usize,
        kept: bool,
        unfinished: bool,
        free: Option<u64>,
    },
    Refused {
        id: usize,
        reason: Reason,
    },
}

#[derive(Debug, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub(crate) enum Reason {
    Gone,
    NoLongerSafe {
        #[serde(flatten)]
        verdict: Verdict,
    },
    UsedMeanwhile,
    UnexpectedPlace,
    /// The Recycle Bin of Windows cannot hold it, so it would be deleted for good.
    BinTooSmall,
    Failed {
        message: String,
    },
}

impl From<Refusal> for Reason {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::Gone => Self::Gone,
            Refusal::NoLongerSafe(verdict) => Self::NoLongerSafe { verdict },
            Refusal::UsedMeanwhile => Self::UsedMeanwhile,
            Refusal::UnexpectedPlace => Self::UnexpectedPlace,
            Refusal::Failed(e) if e.kind() == io::ErrorKind::QuotaExceeded => Self::BinTooSmall,
            Refusal::Failed(e) => Self::Failed {
                message: e.to_string(),
            },
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct Summary {
    pub before: Space,
    pub after: Space,
    pub stopped: bool,
}

/// What happens to one chosen item: the cleaner, the item, the time of the scan, the rules
/// and fresh facts about the computer.
type Act<'a> = &'a mut dyn FnMut(
    &mut Cleaner,
    &Candidate,
    i64,
    &Catalog,
    &mut dyn FnMut() -> Machine,
) -> Result<Removed, Refusal>;

impl Session {
    pub(crate) fn new(home: PathBuf) -> Self {
        Self {
            home,
            check_docker: true,
            work: Mutex::new(()),
            last: Mutex::new(None),
            scans: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            removing: AtomicBool::new(false),
        }
    }

    pub(crate) fn disk(&self) -> Result<Space, Failure> {
        Ok(space(&self.home)?)
    }

    pub(crate) fn kept_dir(&self) -> PathBuf {
        data_dir(&self.home).join("kept")
    }

    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    /// Called when the program is about to end: lets the item in progress finish and leaves
    /// the rest alone. After `limit` the program may end anyway, because the next start
    /// settles what was interrupted. Tells whether nothing is in progress any more.
    pub(crate) fn wind_down(&self, limit: Duration) -> bool {
        let start = Instant::now();
        while self.removing.load(Ordering::Acquire) {
            if start.elapsed() > limit {
                return false;
            }
            // Repeated, because a removal that is just starting clears it.
            self.stop();
            thread::sleep(TICK);
        }
        true
    }

    pub(crate) fn path_of(&self, scan: u32, id: usize) -> Result<PathBuf, Failure> {
        let last = lock(&self.last);
        let scan = last
            .as_ref()
            .filter(|s| s.number == scan)
            .ok_or(Failure::Outdated)?;
        scan.candidates
            .get(id)
            .and_then(Candidate::path)
            .map(PathBuf::from)
            .ok_or(Failure::Outdated)
    }

    /// The installed programs behind these items. Items without one are left out.
    pub(crate) fn apps_of(&self, choice: &Choice) -> Result<Vec<(usize, PathBuf)>, Failure> {
        let last = lock(&self.last);
        let scan = last
            .as_ref()
            .filter(|s| s.number == choice.scan)
            .ok_or(Failure::Outdated)?;
        let app_of = |id: usize| {
            let candidate = scan.candidates.get(id)?;
            match candidate.kind {
                Kind::Program => candidate.path().map(PathBuf::from),
                Kind::AppData => scan
                    .apps
                    .iter()
                    .find(|app| app.name.eq_ignore_ascii_case(&candidate.name))
                    .map(|app| app.path.clone()),
                _ => None,
            }
        };
        Ok(choice
            .ids
            .iter()
            .filter_map(|&id| Some((id, app_of(id)?)))
            .collect())
    }

    pub(crate) fn scan(&self, send: &(dyn Fn(ScanEvent) + Sync)) -> Result<ScanResult, Failure> {
        let _work = self.begin()?;
        // First, because it may put folders back.
        let recovered = settle(&self.home)?;
        let catalog = Catalog::built_in().map_err(Failure::other)?;
        let machine = Machine::current(&self.home, self.check_docker)?;

        let progress = Progress::default();
        let walked = AtomicBool::new(false);
        let tree = thread::scope(|scope| {
            let walk = scope.spawn(|| {
                let (root, options) = scan_root(&machine, &catalog);
                let tree = scan_with(root, &options, &progress);
                walked.store(true, Ordering::Relaxed);
                tree
            });
            while !walked.load(Ordering::Relaxed) && !walk.is_finished() {
                send(ScanEvent::Walking {
                    files: progress.files(),
                    bytes: progress.bytes(),
                });
                thread::sleep(TICK);
            }
            walk.join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
        })?;
        let report = analyse_with(&tree, &machine, &catalog, &mut |phase| {
            send(ScanEvent::Phase { phase });
        });

        let holding: Vec<_> = (0..report.candidates.len())
            .filter(|id| stays_inside(&report.candidates, &report.candidates[*id]).is_some())
            .collect();
        let number = self.scans.fetch_add(1, Ordering::Relaxed) + 1;
        *lock(&self.last) = Some(Scan {
            number,
            since: machine.now,
            candidates: report.candidates.clone(),
            apps: machine.apps,
        });
        Ok(ScanResult {
            scan: number,
            disk: space(&machine.home)?,
            full_access: machine.full_access,
            home: machine.home,
            files: tree.total().files,
            items: report
                .candidates
                .into_iter()
                .enumerate()
                .map(|(id, candidate)| Item {
                    id,
                    trash: can_discard(&candidate) && !holding.contains(&id),
                    erase: can_erase(&candidate),
                    file: candidate.kind == Kind::Personal
                        && candidate.path().is_some_and(Path::is_file),
                    candidate,
                })
                .collect(),
            dead_worktrees: report.dead_worktrees,
            docker: report.docker,
            unreadable: tree
                .skipped
                .iter()
                .filter(|s| matches!(s.reason, SkipReason::Unreadable(_)))
                .count(),
            recovered: recovered.into_iter().map(Into::into).collect(),
        })
    }

    /// Deletes safe items for good.
    pub(crate) fn clean(
        &self,
        choice: &Choice,
        send: &dyn Fn(CleanEvent),
    ) -> Result<Summary, Failure> {
        self.each(
            choice,
            send,
            &mut |cleaner, candidate, _, catalog, facts| cleaner.remove(candidate, catalog, facts),
        )
    }

    /// Deletes for good what the user decided on inside Docker.
    pub(crate) fn erase(
        &self,
        choice: &Choice,
        send: &dyn Fn(CleanEvent),
    ) -> Result<Summary, Failure> {
        self.each(
            choice,
            send,
            &mut |cleaner, candidate, _, catalog, facts| {
                cleaner.erase(candidate, &facts(), catalog)
            },
        )
    }

    /// Moves items the user decided on to the Trash.
    pub(crate) fn trash(
        &self,
        choice: &Choice,
        bin: Bin<'_>,
        send: &dyn Fn(CleanEvent),
    ) -> Result<Summary, Failure> {
        let all = lock(&self.last)
            .as_ref()
            .map_or_else(Vec::new, |scan| scan.candidates.clone());
        self.each(
            choice,
            send,
            &mut |cleaner, candidate, since, catalog, facts| {
                if let Some(inner) = stays_inside(&all, candidate) {
                    return Err(Refusal::NoLongerSafe(inner.verdict.clone()));
                }
                cleaner.discard(candidate, since, &facts(), catalog, bin)
            },
        )
    }

    fn each(
        &self,
        choice: &Choice,
        send: &dyn Fn(CleanEvent),
        act: Act<'_>,
    ) -> Result<Summary, Failure> {
        let _work = self.begin()?;
        let (since, chosen) = self.chosen(choice)?;
        self.removing.store(true, Ordering::Release);
        let removing = Finally(&self.removing);
        self.stop.store(false, Ordering::Relaxed);

        let catalog = Catalog::built_in().map_err(Failure::other)?;
        let mut machine = Machine::current(&self.home, self.check_docker)?;
        let before = space(&self.home)?;
        let (mut cleaner, _) = Cleaner::open(&self.home)?;
        let mut facts = || {
            machine.refresh();
            machine.clone()
        };
        let mut stopped = false;
        for (id, candidate) in chosen {
            if self.stop.load(Ordering::Relaxed) {
                stopped = true;
                break;
            }
            send(CleanEvent::Started { id });
            send(
                match act(&mut cleaner, &candidate, since, &catalog, &mut facts) {
                    Ok(removed) => CleanEvent::Removed {
                        id,
                        kept: removed.kept.is_some(),
                        unfinished: removed.unfinished.is_some(),
                        free: space(&self.home).ok().map(|s| s.free),
                    },
                    Err(refusal) => CleanEvent::Refused {
                        id,
                        reason: refusal.into(),
                    },
                },
            );
        }
        drop(cleaner);
        drop(removing);
        thread::sleep(SETTLE);
        Ok(Summary {
            before,
            after: space(&self.home)?,
            stopped,
        })
    }

    fn chosen(&self, choice: &Choice) -> Result<(i64, Vec<(usize, Candidate)>), Failure> {
        let last = lock(&self.last);
        let scan = last
            .as_ref()
            .filter(|s| s.number == choice.scan)
            .ok_or(Failure::Outdated)?;
        choice
            .ids
            .iter()
            .map(|id| Some((*id, scan.candidates.get(*id)?.clone())))
            .collect::<Option<_>>()
            .map(|chosen| (scan.since, chosen))
            .ok_or(Failure::Outdated)
    }

    fn begin(&self) -> Result<MutexGuard<'_, ()>, Failure> {
        match self.work.try_lock() {
            Ok(guard) => Ok(guard),
            Err(std::sync::TryLockError::Poisoned(e)) => Ok(e.into_inner()),
            Err(std::sync::TryLockError::WouldBlock) => Err(Failure::Busy),
        }
    }
}

/// A folder goes to the Trash with everything in it, so nothing inside may be a thing
/// that has to stay.
fn stays_inside<'a>(all: &'a [Candidate], outer: &Candidate) -> Option<&'a Candidate> {
    let path = outer.path()?;
    all.iter().find(|inner| {
        inner
            .path()
            .is_some_and(|p| p != path && p.starts_with(path))
            && !matches!(inner.verdict, Verdict::Safe { .. })
            && !can_discard(inner)
    })
}

/// Clears the flag on every way out, also after an error or a panic.
struct Finally<'a>(&'a AtomicBool);

impl Drop for Finally<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod every_system {
    use super::*;

    #[test]
    fn a_scan_ends_with_an_answer() {
        let home = tempfile::tempdir().unwrap();
        let mut session = Session::new(dunce::canonicalize(home.path()).unwrap());
        session.check_docker = false;
        let result = session.scan(&|_| {}).unwrap();
        assert!(result.disk.total > 0);
        assert!(session.disk().is_ok());
    }
}

#[cfg(all(test, target_os = "macos"))]
#[allow(clippy::unwrap_used)] // Helpers outside `#[test]` functions may fail the test too.
mod tests {
    use std::{cell::RefCell, fs};

    use super::*;

    fn session() -> (tempfile::TempDir, Session) {
        let home = tempfile::tempdir().unwrap();
        for cache in [".npm/_cacache", ".bun/install/cache", ".ghost"] {
            fs::create_dir_all(home.path().join(cache)).unwrap();
            fs::write(home.path().join(cache).join("blob"), vec![1; 12_000_000]).unwrap();
        }
        let mut session = Session::new(dunce::canonicalize(home.path()).unwrap());
        session.check_docker = false;
        (home, session)
    }

    fn id_of(result: &ScanResult, name: &str) -> usize {
        let found = result.items.iter().find(|i| i.candidate.name == name);
        found.unwrap().id
    }

    #[test]
    fn a_chosen_item_goes_away_and_the_rest_stays() {
        let (home, session) = session();
        let result = session.scan(&|_| {}).unwrap();
        let ids = vec![id_of(&result, "npm packages"), id_of(&result, ".ghost")];
        let events = RefCell::new(vec![]);
        let choice = Choice {
            scan: result.scan,
            ids,
        };
        session
            .clean(&choice, &|e| {
                events.borrow_mut().push(serde_json::to_value(e).unwrap());
            })
            .unwrap();
        assert!(!home.path().join(".npm/_cacache").exists());
        assert!(home.path().join(".bun/install/cache/blob").exists());
        // `.ghost` needs a decision, so the core turns it down even when asked.
        assert!(home.path().join(".ghost/blob").exists());
        let events = events.into_inner();
        let names: Vec<_> = events
            .iter()
            .map(|e| e["event"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["started", "removed", "started", "refused"]);
    }

    #[test]
    fn quitting_finishes_the_item_in_progress_and_leaves_the_rest() {
        let (home, session) = session();
        let result = session.scan(&|_| {}).unwrap();
        let choice = Choice {
            scan: result.scan,
            ids: vec![
                id_of(&result, "npm packages"),
                id_of(&result, "Bun packages"),
            ],
        };
        let (started, wait) = std::sync::mpsc::channel();
        let session = &session;
        thread::scope(|scope| {
            scope.spawn(move || {
                session.clean(&choice, &|e| {
                    if matches!(e, CleanEvent::Started { .. }) {
                        started.send(()).unwrap();
                        // Long enough for the quit to come while this item is being removed.
                        thread::sleep(TICK * 3);
                    }
                })
            });
            wait.recv().unwrap();
            assert!(session.wind_down(Duration::from_secs(60)));
            assert!(!home.path().join(".npm/_cacache").exists());
            assert!(home.path().join(".bun/install/cache/blob").exists());
        });
        // Nothing runs, so there is nothing to wait for.
        assert!(session.wind_down(Duration::ZERO));
    }

    #[test]
    fn programs_and_their_data_lead_to_the_program() {
        let (_home, session) = session();
        let result = session.scan(&|_| {}).unwrap();
        let known = &result.items[0].candidate;
        let like = |kind: Kind, name: &str, path: &str| Candidate {
            kind,
            name: name.into(),
            location: freespace_rules::Location::Path(path.into()),
            ..known.clone()
        };
        let app = PathBuf::from("/Applications/Notes.app");
        if let Some(scan) = lock(&session.last).as_mut() {
            scan.candidates = vec![
                like(Kind::Program, "Notes", "/Applications/Notes.app"),
                like(Kind::AppData, "notes", "/Users/me/Library/Notes"),
                like(Kind::AppData, "Gone", "/Users/me/Library/Gone"),
                like(Kind::Personal, "Notes", "/Users/me/Notes"),
            ];
            scan.apps = vec![App {
                name: "Notes".into(),
                path: app.clone(),
                id: None,
            }];
        }
        let choice = Choice {
            scan: result.scan,
            ids: vec![0, 1, 2, 3, 99],
        };
        let found = session.apps_of(&choice).unwrap();
        assert_eq!(found, [(0, app.clone()), (1, app)]);
    }

    #[test]
    fn a_question_can_go_to_the_trash_and_a_safe_item_cannot() {
        let (home, session) = session();
        let result = session.scan(&|_| {}).unwrap();
        let ghost = id_of(&result, ".ghost");
        let npm = id_of(&result, "npm packages");
        assert!(result.items[ghost].trash && !result.items[npm].trash);
        let bin = home.path().join("bin");
        let choice = Choice {
            scan: result.scan,
            ids: vec![ghost, npm],
        };
        let events = RefCell::new(vec![]);
        session
            .trash(&choice, &mut |path| fs::rename(path, &bin), &|e| {
                events.borrow_mut().push(serde_json::to_value(e).unwrap());
            })
            .unwrap();
        assert!(bin.join("blob").exists() && !home.path().join(".ghost").exists());
        assert!(home.path().join(".npm/_cacache/blob").exists());
        assert_eq!(events.into_inner()[3]["reason"]["code"], "unexpected_place");
    }

    #[test]
    fn a_folder_stays_with_what_has_to_stay_inside() {
        let (home, session) = session();
        let result = session.scan(&|_| {}).unwrap();
        let ghost = id_of(&result, ".ghost");
        if let Some(scan) = lock(&session.last).as_mut() {
            let mut inner = scan.candidates[ghost].clone();
            inner.location =
                freespace_rules::Location::Path(session.home.join(".ghost").join("work"));
            inner.verdict = Verdict::Keep { holds: vec![] };
            scan.candidates.push(inner);
        }
        let choice = Choice {
            scan: result.scan,
            ids: vec![ghost],
        };
        let events = RefCell::new(vec![]);
        session
            .trash(&choice, &mut |_| panic!("nothing may move"), &|e| {
                events.borrow_mut().push(serde_json::to_value(e).unwrap());
            })
            .unwrap();
        assert_eq!(events.into_inner()[1]["reason"]["code"], "no_longer_safe");
        assert!(home.path().join(".ghost/blob").exists());
    }

    #[test]
    fn nothing_on_the_disk_can_be_erased() {
        let (home, session) = session();
        let result = session.scan(&|_| {}).unwrap();
        assert!(result.items.iter().all(|item| !item.erase));
        let choice = Choice {
            scan: result.scan,
            ids: vec![id_of(&result, ".ghost"), id_of(&result, "npm packages")],
        };
        let refused = RefCell::new(0);
        session
            .erase(&choice, &|e| {
                *refused.borrow_mut() += usize::from(matches!(e, CleanEvent::Refused { .. }));
            })
            .unwrap();
        assert_eq!(refused.into_inner(), 2);
        assert!(home.path().join(".ghost/blob").exists());
        assert!(home.path().join(".npm/_cacache/blob").exists());
    }

    #[test]
    fn numbers_from_an_older_scan_are_rejected() {
        let (home, session) = session();
        let old = session.scan(&|_| {}).unwrap();
        session.scan(&|_| {}).unwrap();
        let choice = Choice {
            scan: old.scan,
            ids: vec![0],
        };
        assert!(matches!(
            session.clean(&choice, &|_| {}),
            Err(Failure::Outdated)
        ));
        assert!(matches!(
            session.path_of(old.scan, 0),
            Err(Failure::Outdated)
        ));
        assert!(home.path().join(".npm/_cacache/blob").exists());
    }

    #[test]
    fn stopping_leaves_the_items_that_have_not_started() {
        let (home, session) = session();
        let result = session.scan(&|_| {}).unwrap();
        let choice = Choice {
            scan: result.scan,
            ids: vec![
                id_of(&result, "npm packages"),
                id_of(&result, "Bun packages"),
            ],
        };
        let summary = session
            .clean(&choice, &|e| {
                if matches!(e, CleanEvent::Started { .. }) {
                    session.stop();
                }
            })
            .unwrap();
        assert!(summary.stopped);
        assert!(!home.path().join(".npm/_cacache").exists());
        assert!(home.path().join(".bun/install/cache/blob").exists());
    }

    #[test]
    fn a_second_task_does_not_start_while_one_runs() {
        let (_home, session) = session();
        let _running = session.begin().unwrap();
        assert!(matches!(session.scan(&|_| {}), Err(Failure::Busy)));
    }
}
