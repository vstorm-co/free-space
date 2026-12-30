//! Text for people. Programs should read `--json`.

use std::{
    io::{self, Write},
    path::Path,
};

use freespace_rules::{Candidate, DockerStatus, Kind, Location, Machine};
use freespace_verdict::{Doubt, Hold, Restore, Verdict};

use crate::{
    Output,
    language::{Language, language, name, rule_text, say},
};

/// Items below this size share one line.
const SMALL: u64 = 100_000_000;

pub(crate) fn print(
    out: &mut impl Write,
    output: &Output<'_>,
    machine: &Machine,
    all: bool,
) -> io::Result<()> {
    let read = size(output.scanned_bytes);
    let files = output.scanned_files;
    write!(
        out,
        "{}",
        say!(
            "Scanned: {} files, {}",
            "Przejrzane: {} plików, {}",
            files,
            read
        )
    )?;
    if let Some(disk) = output.disk {
        let (free, total) = (size(disk.free), size(disk.total));
        write!(
            out,
            "{}",
            say!(". Free: {} of {}", ". Wolne: {} z {}", free, total)
        )?;
    }
    writeln!(out)?;

    type Matches = fn(&Verdict) -> bool;
    let sections: [(String, Matches); 3] = [
        (say!("You can remove", "Możesz usunąć"), |v| {
            matches!(v, Verdict::Safe { .. })
        }),
        (say!("You decide", "Zdecyduj"), |v| {
            matches!(v, Verdict::Decide { .. })
        }),
        (say!("Stays", "Zostaje"), |v| {
            matches!(v, Verdict::Keep { .. })
        }),
    ];
    for (title, matches) in sections {
        let found: Vec<&Candidate> = output
            .report
            .candidates
            .iter()
            .filter(|c| matches(&c.verdict))
            .collect();
        if found.is_empty() {
            continue;
        }
        let total = found.iter().map(|c| c.allocated).sum();
        writeln!(out, "\n{title}: {}", size(total))?;
        let (big, small): (Vec<_>, Vec<_>) =
            found.into_iter().partition(|c| all || c.allocated >= SMALL);
        for candidate in big {
            print_candidate(out, candidate, &machine.home)?;
        }
        if !small.is_empty() {
            let total = small.iter().map(|c| c.allocated).sum();
            writeln!(
                out,
                "  {:>8}  {}",
                size(total),
                say!(
                    "Small items: {} (`--all` shows them)",
                    "Drobne pozycje: {} (pokaże je `--all`)",
                    small.len()
                )
            )?;
        }
    }

    for dead in &output.report.dead_worktrees {
        writeln!(
            out,
            "\n{}: {}",
            short(&dead.repository, &machine.home),
            say!(
                "git remembers deleted worktrees ({}). Tidy up with `git worktree prune`.",
                "git pamięta usunięte worktrees ({}). Porządkuje je `git worktree prune`.",
                dead.missing.len()
            )
        )?;
    }
    match output.report.docker {
        DockerStatus::NotRunning => writeln!(
            out,
            "\n{}",
            say!(
                "Docker does not answer, so it is not counted.",
                "Docker nie odpowiada, więc go nie policzyłem."
            )
        )?,
        DockerStatus::Remote => writeln!(
            out,
            "\n{}",
            say!(
                "Docker runs on another computer, so it is skipped.",
                "Docker działa na innym komputerze, więc go pomijam."
            )
        )?,
        DockerStatus::Checked | DockerStatus::NotInstalled | DockerStatus::Skipped => {}
    }
    if !output.skipped.is_empty() || !output.unreadable.is_empty() {
        writeln!(
            out,
            "\n{}",
            say!(
                "Skipped folders (data of other programs, cloud): {}. No access: {}.",
                "Pominięte foldery (dane innych aplikacji, chmura): {}. Bez dostępu: {}.",
                output.skipped.len(),
                output.unreadable.len()
            )
        )?;
    }
    writeln!(
        out,
        "{}",
        say!(
            "Nothing was removed. `freespace clean` does that.",
            "Nic nie zostało usunięte. Usuwa `freespace clean`."
        )
    )
}

pub(crate) fn print_candidate(
    out: &mut impl Write,
    candidate: &Candidate,
    home: &Path,
) -> io::Result<()> {
    writeln!(
        out,
        "  {:>8}  {}",
        size(candidate.allocated),
        name(candidate)
    )?;
    if let Location::Path(path) = &candidate.location {
        writeln!(out, "            {}", short(path, home))?;
    }
    writeln!(out, "            {}", explain(candidate))
}

pub(crate) fn explain(candidate: &Candidate) -> String {
    let mut parts = reasons(&candidate.verdict, &candidate.evidence.restore);
    if let Some(project) = &candidate.worktree_of {
        parts.insert(
            0,
            say!("a worktree of {project}", "worktree projektu {project}"),
        );
    }
    // The way back is what a decision about code depends on.
    if let (Verdict::Decide { .. }, Kind::Project | Kind::ProjectDependencies) =
        (&candidate.verdict, candidate.kind)
        && let Restore::Command(command) = &candidate.evidence.restore
    {
        parts.push(say!("comes back with `{}`", "wróci przez `{}`", command));
    }
    // Shared APFS blocks and hard links: the listed size may not come back in full.
    if let Some(exclusive) = candidate
        .exclusive
        .filter(|e| *e < candidate.allocated / 10 * 9)
    {
        parts.push(say!(
            "frees at least {}, the rest may be shared",
            "na pewno zwolni {}, reszta bywa współdzielona",
            size(exclusive)
        ));
    }
    parts.join("; ")
}

pub(crate) fn reasons(verdict: &Verdict, restore: &Restore) -> Vec<String> {
    match verdict {
        Verdict::Safe { save_first } => {
            let mut parts = vec![match restore {
                Restore::Automatic => say!(
                    "comes back on its own when needed",
                    "odtworzy się samo, gdy będzie potrzebne"
                ),
                Restore::Command(command) => {
                    say!("comes back with `{}`", "wróci przez `{}`", command)
                }
                Restore::NotKnown => say!(
                    "no known way to restore it",
                    "nie wiadomo, jak to odtworzyć"
                ),
            }];
            if !save_first.is_empty() {
                let names: Vec<_> = save_first
                    .iter()
                    .take(3)
                    .map(|p| p.display().to_string())
                    .collect();
                let more = save_first.len().saturating_sub(3);
                let more = if more > 0 {
                    say!(" and {} more", " i {} innych", more)
                } else {
                    String::new()
                };
                parts.push(say!(
                    "save first: {}{}",
                    "najpierw zachowaj: {}{}",
                    names.join(", "),
                    more
                ));
            }
            parts
        }
        Verdict::Decide { doubts } => doubts.iter().map(doubt).collect(),
        Verdict::Keep { holds } => holds.iter().map(hold).collect(),
    }
}

fn hold(hold: &Hold) -> String {
    match hold {
        Hold::InUse { by } => say!("in use now by {}", "teraz używa tego: {}", by.join(", ")),
        Hold::UnsavedChanges { files } => say!(
            "unsaved changes in git, files: {files}",
            "niezapisane zmiany w git, plików: {files}"
        ),
        Hold::CommitsOnlyHere => say!(
            "has commits that exist nowhere else",
            "ma commity, których nie ma nigdzie indziej"
        ),
        Hold::GitOperationInProgress => say!(
            "a merge, rebase or similar is in progress",
            "trwa merge, rebase lub podobna operacja"
        ),
        Hold::LockedWorktree => say!(
            "the worktree is locked in git",
            "worktree jest zablokowany w git"
        ),
        Hold::TrackedByGit => say!(
            "these files are part of the repository",
            "te pliki są częścią repozytorium"
        ),
        Hold::BelongsToProgram { program } => {
            say!(
                "belongs to {program}; clean it up there",
                "należy do programu {program}; porządki rób w nim"
            )
        }
        Hold::UntilRestart => say!(
            "comes back after a restart, or when big programs are closed",
            "wróci po restarcie albo gdy zamkniesz duże programy"
        ),
        Hold::UsedLately { days: 0 } => say!("used today", "używane dzisiaj"),
        Hold::UsedLately { days } => say!(
            "used recently, days ago: {days}",
            "używane niedawno, dni temu: {days}"
        ),
        Hold::PartOfSystem => say!("part of the system", "część systemu"),
        Hold::OutsideHome => say!(
            "outside the home folder, so it is only shown",
            "poza katalogiem domowym, więc tylko to pokazuję"
        ),
        Hold::ManySmallPieces => say!("many small files", "wiele drobnych plików"),
    }
}

fn doubt(doubt: &Doubt) -> String {
    match doubt {
        Doubt::CannotBeRestored => say!(
            "cannot be brought back once removed",
            "po usunięciu nie wróci"
        ),
        Doubt::UsageNotChecked => say!(
            "could not check whether something uses it",
            "nie udało się sprawdzić, czy coś tego używa"
        ),
        Doubt::NotFullyRead => say!(
            "some files could not be read",
            "części plików nie dało się odczytać"
        ),
        Doubt::ChangedRecently { days: 0 } => say!(
            "changed in the last 24 hours",
            "zmieniane w ciągu ostatniej doby"
        ),
        Doubt::ChangedRecently { days } => say!(
            "last changed, days ago: {days}",
            "ostatnia zmiana, dni temu: {days}"
        ),
        Doubt::GitCheckFailed => say!(
            "git did not answer properly",
            "git nie odpowiedział poprawnie"
        ),
        Doubt::GitIgnoresChanges { files } => {
            say!(
                "git was told to ignore changes, files: {files}",
                "git ma wyłączone śledzenie zmian, plików: {files}"
            )
        }
        Doubt::CommitsOnlyInLocalBranch => {
            say!(
                "the commits are only in a local branch, not on a server",
                "commity są tylko w lokalnej gałęzi, bez kopii na serwerze"
            )
        }
        Doubt::FilesOnlyHere { files } => say!(
            "has files that git does not keep: {files}",
            "ma pliki, których nie ma w git: {files}"
        ),
        Doubt::HasSubmodules => say!(
            "has submodules, which are not checked",
            "ma submoduły, których nie sprawdzam"
        ),
        Doubt::OwnerNotFound => say!(
            "no program found that made it",
            "nie widzę programu, który to założył"
        ),
        Doubt::MayBelongToProgram { program } => {
            say!("may belong to {program}", "może należeć do {program}")
        }
        Doubt::MayBelongToProject { path } => {
            say!(
                "may be data of your project {}",
                "może to dane Twojego projektu {}",
                path.display()
            )
        }
        Doubt::HoldsRepository => say!(
            "has other repositories or worktrees inside",
            "w środku są inne repozytoria lub worktrees"
        ),
        Doubt::MayHoldSecrets { files } => {
            say!(
                "may hold keys or logins, files: {files}",
                "może zawierać klucze lub loginy, plików: {files}"
            )
        }
        Doubt::NotUsedFor { days } => {
            say!("not used for days: {days}", "nieużywane od dni: {days}")
        }
        Doubt::NoSignOfUse => say!("no sign of use", "nie widzę śladów używania"),
        Doubt::CreatedAgo { days } => {
            say!("created, days ago: {days}", "utworzone, dni temu: {days}")
        }
        Doubt::UsedByStopped { containers } => {
            say!(
                "needed by the stopped container {}",
                "potrzebuje go zatrzymany kontener: {}",
                containers.join(", ")
            )
        }
        Doubt::LooksLikeDatabase { engine } => say!(
            "looks like a {engine} database",
            "wygląda na bazę danych {engine}"
        ),
        Doubt::LeftByProject { project } => {
            say!("from the project {project}", "z projektu {project}")
        }
        Doubt::Unnamed => say!(
            "named by Docker, usually for a container that is long gone",
            "Docker nazwał go sam, zwykle dla dawno usuniętego kontenera"
        ),
        Doubt::CopyOfProject { project } => say!(
            "another copy of the project {project}",
            "druga kopia projektu {project}"
        ),
        Doubt::UsedAround { by } => say!(
            "in use around it by {}",
            "w folderze wokół pracuje: {}",
            by.join(", ")
        ),
        Doubt::NotInGit => say!("git does not keep it", "nie ma tego w git"),
        Doubt::AlreadyInstalled { program } => say!(
            "an installer, and {program} is already installed",
            "instalator, a {program} jest już zainstalowany"
        ),
        Doubt::Costly { reason } => rule_text(reason).into_owned(),
    }
}

pub(crate) fn short(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(inside) => format!("~/{}", inside.display()),
        Err(_) => path.display().to_string(),
    }
}

/// Decimal units, as in Finder.
pub(crate) fn size(bytes: u64) -> String {
    let (value, unit) = match bytes {
        0..1_000_000 => return format!("{} kB", bytes / 1000),
        1_000_000..1_000_000_000 => (bytes as f64 / 1e6, "MB"),
        _ => (bytes as f64 / 1e9, "GB"),
    };
    let digits = usize::from(unit == "GB");
    let text = format!("{value:.digits$} {unit}");
    match language() {
        Language::En => text,
        Language::Pl => text.replace('.', ","),
    }
}

#[cfg(test)]
mod tests {
    use super::size;

    #[test]
    fn sizes_use_decimal_units() {
        assert_eq!(size(999_999), "999 kB");
        assert_eq!(size(232_400_000), "232 MB");
        assert_eq!(size(21_540_000_000), "21.5 GB");
    }
}
