//! Choosing, confirming and reporting removals.

use std::{
    collections::BTreeSet,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

use freespace_clean::{Cleaner, Recovered, Refusal, Removed, Stage, history, kept};
use freespace_rules::{Candidate, Catalog, Machine, analyse, scan_options};
use freespace_scan::{scan, space};
use freespace_verdict::{Restore, Verdict};

use crate::{
    language::{name, rule_text, say},
    text::{print_candidate, reasons, short, size},
};

/// Returns false when anything chosen was not removed.
pub(crate) fn run(home: &Path, paths: &[PathBuf], no_docker: bool, yes: bool) -> io::Result<bool> {
    if !yes && !io::stdin().is_terminal() {
        return Err(io::Error::other(say!(
            "removal needs confirmation in a terminal, or `--yes` with folders named",
            "usuwanie wymaga potwierdzenia w terminalu albo `--yes` z podanymi folderami",
        )));
    }
    let catalog = Catalog::built_in().map_err(io::Error::other)?;
    let mut machine = Machine::current(home)?;
    machine.check_docker = !no_docker;
    let home = machine.home.clone();
    // Before the scan, because it may put folders back.
    let (mut cleaner, recovered) = Cleaner::open(&home).map_err(|e| match e.kind() {
        io::ErrorKind::ResourceBusy => io::Error::other(say!(
            "another removal is still running",
            "inne usuwanie jeszcze trwa"
        )),
        _ => e,
    })?;
    for item in &recovered {
        report_recovered(item);
    }

    println!("{}", say!("Scanning {}…", "Skanuję {}…", home.display()));
    let tree = scan(&home, &scan_options(&home))?;
    let safe: Vec<Candidate> = analyse(&tree, &machine, &catalog)
        .candidates
        .into_iter()
        .filter(|c| matches!(c.verdict, Verdict::Safe { .. }))
        .collect();
    drop(tree);

    let chosen = if paths.is_empty() {
        choose(&safe, &home)?
    } else {
        by_path(&safe, paths)?
    };
    if chosen.is_empty() || !(yes || confirm(&chosen, &home)?) {
        println!(
            "{}",
            say!("Nothing was removed.", "Nic nie zostało usunięte.")
        );
        return Ok(true);
    }

    let before = space(&home).ok();
    let mut all_removed = true;
    let mut facts = || {
        machine.refresh();
        machine.clone()
    };
    for candidate in chosen {
        print!("{}… ", name(candidate));
        io::stdout().flush()?;
        match cleaner.remove(candidate, &catalog, &mut facts) {
            Ok(removed) => {
                all_removed &= removed.unfinished.is_none();
                report_removed(&removed, &home);
            }
            Err(refusal) => {
                all_removed = false;
                println!("{}", say!("stays: {}", "zostaje: {}", explain(&refusal)));
            }
        }
    }
    if let (Some(before), Ok(after)) = (before, space(&home)) {
        println!(
            "\n{}",
            say!(
                "Free space: {} → {}. `freespace history` shows how to bring things back.",
                "Wolne miejsce: {} → {}. Jak coś przywrócić, pokaże `freespace history`.",
                size(before.free),
                size(after.free)
            )
        );
    }
    Ok(all_removed)
}

fn choose<'a>(safe: &'a [Candidate], home: &Path) -> io::Result<Vec<&'a Candidate>> {
    if safe.is_empty() {
        return Ok(vec![]);
    }
    let mut out = io::stdout().lock();
    for (i, candidate) in safe.iter().enumerate() {
        write!(out, "{:>3}.", i + 1)?;
        print_candidate(&mut out, candidate, home)?;
    }
    write!(
        out,
        "\n{} ",
        say!(
            "What to remove? Give numbers, like 1,3-5, or \"all\". Enter removes nothing:",
            "Co usunąć? Podaj numery, np. 1,3-5, albo „wszystko”. Enter niczego nie usuwa:"
        )
    )?;
    out.flush()?;
    drop(out);
    let numbers = parse_choice(&read_line()?, safe.len()).ok_or_else(|| {
        io::Error::other(say!(
            "that choice is not clear, so nothing is removed",
            "nie rozumiem wyboru, więc niczego nie usuwam"
        ))
    })?;
    Ok(numbers.into_iter().map(|n| &safe[n - 1]).collect())
}

/// Numbers from 1 to `count`. `None` when any part is not understood.
fn parse_choice(text: &str, count: usize) -> Option<BTreeSet<usize>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(BTreeSet::new());
    }
    if ["all", "wszystko"]
        .iter()
        .any(|all| text.eq_ignore_ascii_case(all))
    {
        return Some((1..=count).collect());
    }
    let mut numbers = BTreeSet::new();
    for part in text.split(',') {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let (from, to): (usize, usize) = (from.trim().parse().ok()?, to.trim().parse().ok()?);
        if from == 0 || from > to || to > count {
            return None;
        }
        numbers.extend(from..=to);
    }
    Some(numbers)
}

fn by_path<'a>(safe: &'a [Candidate], paths: &[PathBuf]) -> io::Result<Vec<&'a Candidate>> {
    let mut chosen: Vec<&Candidate> = vec![];
    for path in paths {
        let not_safe = || {
            io::Error::other(say!(
                "{} is not on the list \"You can remove\", so nothing is removed",
                "{} nie jest na liście „Możesz usunąć”, więc niczego nie usuwam",
                path.display()
            ))
        };
        let real = dunce::canonicalize(path).map_err(|_| not_safe())?;
        let found = safe
            .iter()
            .find(|c| c.path() == Some(&real))
            .ok_or_else(not_safe)?;
        if !chosen.iter().any(|c| c.path() == found.path()) {
            chosen.push(found);
        }
    }
    Ok(chosen)
}

fn confirm(chosen: &[&Candidate], home: &Path) -> io::Result<bool> {
    println!(
        "\n{}",
        say!(
            "To be removed for good, skipping the trash:",
            "Do usunięcia na stałe, bez kosza:"
        )
    );
    for candidate in chosen {
        let place = candidate
            .path()
            .map_or_else(|| "Docker".into(), |p| short(p, home));
        println!(
            "  {:>8}  {} ({place})",
            size(candidate.allocated),
            name(candidate)
        );
    }
    let certain = chosen.iter().filter_map(|c| c.exclusive).sum();
    print!(
        "{} ",
        say!(
            "At least {} will come back. Type \"yes\" to remove:",
            "Na pewno wróci {}. Wpisz „tak”, żeby usunąć:",
            size(certain)
        )
    );
    io::stdout().flush()?;
    let answer = read_line()?;
    Ok(["yes", "tak"]
        .iter()
        .any(|yes| answer.trim().eq_ignore_ascii_case(yes)))
}

fn read_line() -> io::Result<String> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line)
}

fn explain(refusal: &Refusal) -> String {
    match refusal {
        Refusal::Gone => say!(
            "it is gone or has changed since the scan",
            "już tego nie ma albo zmieniło się od skanu"
        ),
        // Not safe, so the way to restore it does not matter here.
        Refusal::NoLongerSafe(verdict) => reasons(verdict, &Restore::NotKnown).join("; "),
        Refusal::UsedMeanwhile => say!(
            "something started using it, so it was put back",
            "coś zaczęło tego używać w trakcie, wróciło na miejsce"
        ),
        Refusal::UnexpectedPlace => say!(
            "not a plain folder inside the home folder",
            "to nie jest zwykły folder w katalogu domowym"
        ),
        Refusal::Failed(e) => say!("error: {}", "błąd: {}", e),
    }
}

fn report_removed(removed: &Removed, home: &Path) {
    match &removed.unfinished {
        None => println!("{}", say!("removed", "usunięte")),
        Some(e) => println!(
            "{}",
            say!(
                "some files resist ({}), the next `clean` will try again",
                "część plików stawia opór ({}), spróbuję przy następnym `clean`",
                e
            )
        ),
    }
    if let Some(kept) = &removed.kept {
        println!(
            "    {}",
            say!("saved files: {}", "zachowane pliki: {}", short(kept, home))
        );
    }
}

fn report_recovered(item: &Recovered) {
    let name = rule_text(&item.entry.name);
    match &item.result {
        Ok(Stage::PutBack) => println!(
            "{}",
            say!(
                "Interrupted removal: {} is back in its place.",
                "Przerwane usuwanie: {} wraca na miejsce.",
                name
            )
        ),
        Ok(Stage::Done) => println!(
            "{}",
            say!(
                "Interrupted removal: {} is now fully removed.",
                "Przerwane usuwanie: {} usunięte do końca.",
                name
            )
        ),
        Ok(Stage::Trashed) => println!(
            "{}",
            say!(
                "Interrupted removal: {} is in the Trash.",
                "Przerwane usuwanie: {} jest w Koszu.",
                name
            )
        ),
        Ok(_) => println!(
            "{}",
            say!(
                "Interrupted removal: unknown whether {} was removed.",
                "Przerwane usuwanie: nie wiem, czy {} zostało usunięte.",
                name
            )
        ),
        Err(e) => println!(
            "{}",
            say!(
                "Interrupted removal: {} is still waiting ({}).",
                "Przerwane usuwanie: {} nadal czeka ({}).",
                name,
                e
            )
        ),
    }
}

pub(crate) fn print_history(home: &Path) -> io::Result<()> {
    let home = dunce::canonicalize(home)?;
    let mut out = io::stdout().lock();
    let records = history(&home)?;
    let removed = records
        .iter()
        .rev()
        .filter(|r| matches!(r.stage, Stage::Done | Stage::Trashed | Stage::Deleting));
    let mut empty = true;
    for record in removed {
        empty = false;
        let entry = &record.entry;
        writeln!(
            out,
            "  {:>8}  {}",
            size(entry.allocated),
            rule_text(&entry.name)
        )?;
        if let Some(path) = &entry.path {
            writeln!(out, "            {}", short(path, &home))?;
        }
        if record.stage == Stage::Deleting {
            writeln!(
                out,
                "            {}",
                say!(
                    "unfinished, `freespace clean` will finish it",
                    "niedokończone, dokończy je `freespace clean`"
                )
            )?;
        }
        if record.stage == Stage::Trashed {
            let note = say!(
                "moved to the Trash; put it back from there",
                "w Koszu; stamtąd można przywrócić"
            );
            writeln!(out, "            {note}")?;
            continue;
        }
        let back = match (&entry.worktree, &entry.path, &entry.restore) {
            (Some(origin), Some(path), _) => {
                let what = origin.branch.as_deref().map_or_else(
                    || format!("--detach {} {}", quote(path), origin.commit),
                    |branch| format!("{} {branch}", quote(path)),
                );
                let command = format!("git -C {} worktree add {what}", quote(&origin.common_dir));
                say!("comes back with: {}", "wróci przez: {}", command)
            }
            (_, _, Restore::Command(command)) => {
                say!("comes back with: {}", "wróci przez: {}", command)
            }
            _ => say!(
                "comes back on its own when needed",
                "odtworzy się samo, gdy będzie potrzebne"
            ),
        };
        writeln!(out, "            {back}")?;
        if let Some(kept) = kept(&home, entry) {
            writeln!(
                out,
                "            {}",
                say!("saved files: {}", "zachowane pliki: {}", quote(&kept))
            )?;
        }
    }
    if empty {
        writeln!(
            out,
            "{}",
            say!(
                "Nothing has been removed yet.",
                "Jeszcze nic nie zostało usunięte."
            )
        )?;
    }
    Ok(())
}

/// For pasting into a POSIX shell.
fn quote(path: &Path) -> String {
    let text = path.display().to_string();
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-".contains(c);
    if text.chars().all(plain) {
        text
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_choice_is_exact_or_rejected() {
        assert_eq!(parse_choice("\n", 5), Some(BTreeSet::new()));
        assert_eq!(parse_choice("1, 3-4", 5), Some(BTreeSet::from([1, 3, 4])));
        assert_eq!(parse_choice("Wszystko", 2), Some(BTreeSet::from([1, 2])));
        for bad in ["0", "6", "4-2", "1,x", "tak", "1-9"] {
            assert_eq!(parse_choice(bad, 5), None, "{bad}");
        }
    }

    #[test]
    fn paths_are_quoted_for_the_shell() {
        assert_eq!(quote(Path::new("/a/b-1")), "/a/b-1");
        assert_eq!(quote(Path::new("/a b/it's")), r"'/a b/it'\''s'");
    }
}
