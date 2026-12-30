//! Installed desktop programs and the traces of their use.

use std::{fs, path::Path, process::Command, time::Duration, time::UNIX_EPOCH};

use freespace_scan::Tree;
use freespace_verdict::{Doubt, Evidence, Hold, Restore, Usage};

use crate::{Candidate, Kind, Machine, machine::App, time::day_of};

const SMALLEST: u64 = 50_000_000;
/// Days without use after which a program becomes a question. It can be installed again.
const UNUSED: u32 = 30;

pub(crate) fn find(tree: &Tree, machine: &Machine) -> Vec<Candidate> {
    let apps: Vec<_> = machine
        .apps
        .iter()
        .filter_map(|app| Some((app, tree.find(&app.path)?)))
        .filter(|(_, id)| tree.dir(*id).allocated >= SMALLEST)
        .collect();
    let opened = opened(&apps.iter().map(|(app, _)| *app).collect::<Vec<_>>());
    apps.iter()
        .zip(opened)
        .map(|((app, id), opened)| {
            let used = opened.max(last_trace(app, &machine.home));
            let mut evidence = Evidence::new(
                Restore::Command("install it again".into()),
                machine.usage(&app.path),
            );
            // A program in use needs no older traces.
            if !matches!(evidence.usage, Usage::InUse { .. }) {
                match used.map(|time| machine.days_since(time)) {
                    None => evidence.doubts.push(Doubt::NoSignOfUse),
                    Some(days) if days >= UNUSED => {
                        evidence.doubts.push(Doubt::NotUsedFor { days });
                    }
                    Some(days) => evidence.holds.push(Hold::UsedLately { days }),
                }
            }
            Candidate {
                modified: used,
                ..Candidate::in_tree(Kind::Program, app.name.clone(), tree, *id, evidence)
            }
        })
        .collect()
}

/// When each program was last opened, as far as Spotlight knows.
fn opened(apps: &[&App]) -> Vec<Option<i64>> {
    let unknown = || vec![None; apps.len()];
    if apps.is_empty() || !cfg!(target_os = "macos") {
        return unknown();
    }
    let mut command = Command::new("/usr/bin/mdls");
    command.args(["-raw", "-name", "kMDItemLastUsedDate"]);
    command.args(apps.iter().map(|app| &app.path));
    // Spotlight may be off. The traces below still tell something then.
    let Ok((true, out)) = crate::process::output(&mut command, Duration::from_secs(10)) else {
        return unknown();
    };
    let dates: Vec<_> = out
        .split(|b| *b == 0)
        .map(|text| day_of(&String::from_utf8_lossy(text)))
        .collect();
    if dates.len() == apps.len() {
        dates
    } else {
        unknown()
    }
}

/// Newest change to the files that programs write while they run.
fn last_trace(app: &App, home: &Path) -> Option<i64> {
    let library = home.join("Library");
    let by_id = app.id.iter().flat_map(|id| {
        [
            format!("Preferences/{id}.plist"),
            format!("Caches/{id}"),
            format!("HTTPStorages/{id}"),
            format!("Saved Application State/{id}.savedState"),
        ]
    });
    by_id
        .chain([format!("Application Support/{}", app.name)])
        .filter_map(|trace| {
            let modified = fs::metadata(library.join(trace)).ok()?.modified().ok()?;
            let time = modified.duration_since(UNIX_EPOCH).ok()?;
            Some(time.as_secs() as i64)
        })
        .max()
}
