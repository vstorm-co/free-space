//! Polish text for people. Programs should read `--json`.

use std::{
    io::{self, Write},
    path::Path,
};

use freespace_rules::{Candidate, DockerStatus, Location, Machine};
use freespace_verdict::{Doubt, Hold, Restore, Verdict};

use crate::Output;

/// Items below this size share one line.
const SMALL: u64 = 100_000_000;

pub(crate) fn print(
    out: &mut impl Write,
    output: &Output<'_>,
    machine: &Machine,
    all: bool,
) -> io::Result<()> {
    write!(
        out,
        "Przejrzane: {} plików, {}",
        output.scanned_files,
        size(output.scanned_bytes)
    )?;
    if let Some(disk) = output.disk {
        write!(out, ". Wolne: {} z {}", size(disk.free), size(disk.total))?;
    }
    writeln!(out)?;

    type Matches = fn(&Verdict) -> bool;
    let sections: [(&str, Matches); 3] = [
        ("Możesz usunąć", |v| matches!(v, Verdict::Safe { .. })),
        ("Zdecyduj", |v| matches!(v, Verdict::Decide { .. })),
        ("Zostaje", |v| matches!(v, Verdict::Keep { .. })),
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
                "  {:>8}  Drobne pozycje: {} (pokaże je `--all`)",
                size(total),
                small.len()
            )?;
        }
    }

    for dead in &output.report.dead_worktrees {
        writeln!(
            out,
            "\n{}: git pamięta usunięte worktrees ({}). Porządkuje je `git worktree prune`.",
            short(&dead.repository, &machine.home),
            dead.missing.len()
        )?;
    }
    match output.report.docker {
        DockerStatus::NotRunning => {
            writeln!(out, "\nDocker nie odpowiada, więc go nie policzyłem.")?
        }
        DockerStatus::Remote => {
            writeln!(out, "\nDocker działa na innym komputerze, więc go pomijam.")?
        }
        DockerStatus::Checked | DockerStatus::NotInstalled | DockerStatus::Skipped => {}
    }
    if !output.skipped.is_empty() || !output.unreadable.is_empty() {
        writeln!(
            out,
            "\nPominięte foldery (dane innych aplikacji, chmura): {}. Bez dostępu: {}.",
            output.skipped.len(),
            output.unreadable.len()
        )?;
    }
    writeln!(out, "Nic nie zostało usunięte. Usuwa `freespace clean`.")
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
        candidate.name
    )?;
    if let Location::Path(path) = &candidate.location {
        writeln!(out, "            {}", short(path, home))?;
    }
    writeln!(out, "            {}", explain(candidate))
}

pub(crate) fn explain(candidate: &Candidate) -> String {
    let mut parts = reasons(&candidate.verdict, &candidate.evidence.restore);
    // Shared APFS blocks and hard links: the listed size may not come back in full.
    if let Some(exclusive) = candidate
        .exclusive
        .filter(|e| *e < candidate.allocated / 10 * 9)
    {
        parts.push(format!(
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
                Restore::Automatic => "odtworzy się samo, gdy będzie potrzebne".to_owned(),
                Restore::Command(command) => format!("wróci przez `{command}`"),
                Restore::NotKnown => "nie wiadomo, jak to odtworzyć".to_owned(),
            }];
            if !save_first.is_empty() {
                let names: Vec<_> = save_first
                    .iter()
                    .take(3)
                    .map(|p| p.display().to_string())
                    .collect();
                let more = save_first.len().saturating_sub(3);
                let more = if more > 0 {
                    format!(" i {more} innych")
                } else {
                    String::new()
                };
                parts.push(format!("najpierw zachowaj: {}{more}", names.join(", ")));
            }
            parts
        }
        Verdict::Decide { doubts } => doubts.iter().map(doubt).collect(),
        Verdict::Keep { holds } => holds.iter().map(hold).collect(),
    }
}

fn hold(hold: &Hold) -> String {
    match hold {
        Hold::InUse { by } => format!("teraz używa tego: {}", by.join(", ")),
        Hold::UnsavedChanges { files } => format!("niezapisane zmiany w git, plików: {files}"),
        Hold::CommitsOnlyHere => "ma commity, których nie ma nigdzie indziej".into(),
        Hold::GitOperationInProgress => "trwa merge, rebase lub podobna operacja".into(),
        Hold::LockedWorktree => "worktree jest zablokowany w git".into(),
        Hold::TrackedByGit => "te pliki są częścią repozytorium".into(),
        Hold::BelongsToProgram { program } => {
            format!("należy do programu {program}; porządki rób w nim")
        }
        Hold::UsedLately { days: 0 } => "używane dzisiaj".into(),
        Hold::UsedLately { days } => format!("używane niedawno, dni temu: {days}"),
        Hold::PartOfSystem => "część systemu".into(),
        Hold::ManySmallPieces => "wiele drobnych plików".into(),
    }
}

fn doubt(doubt: &Doubt) -> String {
    match doubt {
        Doubt::CannotBeRestored => "po usunięciu nie wróci".into(),
        Doubt::UsageNotChecked => "nie udało się sprawdzić, czy coś tego używa".into(),
        Doubt::NotFullyRead => "części plików nie dało się odczytać".into(),
        Doubt::ChangedRecently { days: 0 } => "zmieniane w ciągu ostatniej doby".into(),
        Doubt::ChangedRecently { days } => format!("ostatnia zmiana, dni temu: {days}"),
        Doubt::GitCheckFailed => "git nie odpowiedział poprawnie".into(),
        Doubt::GitIgnoresChanges { files } => {
            format!("git ma wyłączone śledzenie zmian, plików: {files}")
        }
        Doubt::CommitsOnlyInLocalBranch => {
            "commity są tylko w lokalnej gałęzi, bez kopii na serwerze".into()
        }
        Doubt::HasSubmodules => "ma submoduły, których nie sprawdzam".into(),
        Doubt::OwnerNotFound => "nie widzę programu, który to założył".into(),
        Doubt::MayBelongToProgram { program } => format!("może należeć do {program}"),
        Doubt::MayBelongToProject { path } => {
            format!("może to dane Twojego projektu {}", path.display())
        }
        Doubt::HoldsRepository => "w środku są inne repozytoria lub worktrees".into(),
        Doubt::MayHoldSecrets { files } => {
            format!("może zawierać klucze lub loginy, plików: {files}")
        }
        Doubt::NotUsedFor { days } => format!("nieużywane od dni: {days}"),
        Doubt::NoSignOfUse => "nie widzę śladów używania".into(),
        Doubt::CreatedAgo { days } => format!("utworzone, dni temu: {days}"),
        Doubt::UsedByStopped { containers } => {
            format!(
                "potrzebuje go zatrzymany kontener: {}",
                containers.join(", ")
            )
        }
        Doubt::LooksLikeDatabase { engine } => format!("wygląda na bazę danych {engine}"),
        Doubt::LeftByProject { project } => format!("z projektu {project}"),
        Doubt::Unnamed => "Docker nazwał go sam, zwykle dla dawno usuniętego kontenera".into(),
        Doubt::Costly { reason } => reason.clone(),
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
    format!("{value:.digits$} {unit}").replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::size;

    #[test]
    fn sizes_use_decimal_units_and_a_comma() {
        assert_eq!(size(999_999), "999 kB");
        assert_eq!(size(232_400_000), "232 MB");
        assert_eq!(size(21_540_000_000), "21,5 GB");
    }
}
