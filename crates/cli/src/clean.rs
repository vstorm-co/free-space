//! Choosing, confirming and reporting removals.

use std::{
    collections::BTreeSet,
    fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

use freespace_clean::{Cleaner, Recovered, Refusal, Removed, Stage, history, kept};
use freespace_rules::{Candidate, Catalog, Machine, analyse, scan_options};
use freespace_scan::{scan, space};
use freespace_verdict::{Restore, Verdict};

use crate::text::{print_candidate, reasons, short, size};

/// Returns false when anything chosen was not removed.
pub(crate) fn run(home: &Path, paths: &[PathBuf], no_docker: bool, yes: bool) -> io::Result<bool> {
    if !yes && !io::stdin().is_terminal() {
        return Err(io::Error::other(
            "usuwanie wymaga potwierdzenia w terminalu albo `--yes` z podanymi folderami",
        ));
    }
    let catalog = Catalog::built_in().map_err(io::Error::other)?;
    let mut machine = Machine::current(home)?;
    machine.check_docker = !no_docker;
    let home = machine.home.clone();
    // Before the scan, because it may put folders back.
    let (mut cleaner, recovered) = Cleaner::open(&home).map_err(|e| match e.kind() {
        io::ErrorKind::ResourceBusy => io::Error::other("inne usuwanie jeszcze trwa"),
        _ => e,
    })?;
    for item in &recovered {
        report_recovered(item);
    }

    println!("Skanuję {}…", home.display());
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
        println!("Nic nie zostało usunięte.");
        return Ok(true);
    }

    let before = space(&home).ok();
    let mut all_removed = true;
    let mut facts = || {
        machine.refresh();
        machine.clone()
    };
    for candidate in chosen {
        print!("{}… ", candidate.name);
        io::stdout().flush()?;
        match cleaner.remove(candidate, &catalog, &mut facts) {
            Ok(removed) => {
                all_removed &= removed.unfinished.is_none();
                report_removed(&removed, &home);
            }
            Err(refusal) => {
                all_removed = false;
                println!("zostaje: {}", explain(&refusal));
            }
        }
    }
    if let (Some(before), Ok(after)) = (before, space(&home)) {
        println!(
            "\nWolne miejsce: {} → {}. Jak coś przywrócić, pokaże `freespace history`.",
            size(before.free),
            size(after.free)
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
        "\nCo usunąć? Podaj numery, np. 1,3-5, albo „wszystko”. Enter niczego nie usuwa: "
    )?;
    out.flush()?;
    drop(out);
    let numbers = parse_choice(&read_line()?, safe.len())
        .ok_or_else(|| io::Error::other("nie rozumiem wyboru, więc niczego nie usuwam"))?;
    Ok(numbers.into_iter().map(|n| &safe[n - 1]).collect())
}

/// Numbers from 1 to `count`. `None` when any part is not understood.
fn parse_choice(text: &str, count: usize) -> Option<BTreeSet<usize>> {
    let text = text.trim();
    if text.is_empty() {
        return Some(BTreeSet::new());
    }
    if text.eq_ignore_ascii_case("wszystko") {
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
            io::Error::other(format!(
                "{} nie jest na liście „Możesz usunąć”, więc niczego nie usuwam",
                path.display()
            ))
        };
        let real = fs::canonicalize(path).map_err(|_| not_safe())?;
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
    println!("\nDo usunięcia na stałe, bez kosza:");
    for candidate in chosen {
        let place = candidate
            .path()
            .map_or_else(|| "Docker".into(), |p| short(p, home));
        println!(
            "  {:>8}  {} ({place})",
            size(candidate.allocated),
            candidate.name
        );
    }
    let certain = chosen.iter().filter_map(|c| c.exclusive).sum();
    print!(
        "Na pewno wróci {}. Wpisz „tak”, żeby usunąć: ",
        size(certain)
    );
    io::stdout().flush()?;
    Ok(read_line()?.trim().eq_ignore_ascii_case("tak"))
}

fn read_line() -> io::Result<String> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line)
}

fn explain(refusal: &Refusal) -> String {
    match refusal {
        Refusal::Gone => "już tego nie ma albo zmieniło się od skanu".into(),
        // Not safe, so the way to restore it does not matter here.
        Refusal::NoLongerSafe(verdict) => reasons(verdict, &Restore::NotKnown).join("; "),
        Refusal::UsedMeanwhile => "coś zaczęło tego używać w trakcie, wróciło na miejsce".into(),
        Refusal::UnexpectedPlace => "to nie jest zwykły folder w katalogu domowym".into(),
        Refusal::Failed(e) => format!("błąd: {e}"),
    }
}

fn report_removed(removed: &Removed, home: &Path) {
    match &removed.unfinished {
        None => println!("usunięte"),
        Some(e) => println!("część plików stawia opór ({e}), spróbuję przy następnym `clean`"),
    }
    if let Some(kept) = &removed.kept {
        println!("    zachowane pliki: {}", short(kept, home));
    }
}

fn report_recovered(item: &Recovered) {
    let name = &item.entry.name;
    match &item.result {
        Ok(Stage::PutBack) => println!("Przerwane usuwanie: {name} wraca na miejsce."),
        Ok(Stage::Done) => println!("Przerwane usuwanie: {name} usunięte do końca."),
        Ok(_) => println!("Przerwane usuwanie: nie wiem, czy {name} zostało usunięte."),
        Err(e) => println!("Przerwane usuwanie: {name} nadal czeka ({e})."),
    }
}

pub(crate) fn print_history(home: &Path) -> io::Result<()> {
    let home = fs::canonicalize(home)?;
    let mut out = io::stdout().lock();
    let records = history(&home)?;
    let removed = records
        .iter()
        .rev()
        .filter(|r| matches!(r.stage, Stage::Done | Stage::Deleting));
    let mut empty = true;
    for record in removed {
        empty = false;
        let entry = &record.entry;
        writeln!(out, "  {:>8}  {}", size(entry.allocated), entry.name)?;
        if let Some(path) = &entry.path {
            writeln!(out, "            {}", short(path, &home))?;
        }
        if record.stage == Stage::Deleting {
            writeln!(
                out,
                "            niedokończone, dokończy je `freespace clean`"
            )?;
        }
        let back = match (&entry.worktree, &entry.path, &entry.restore) {
            (Some(origin), Some(path), _) => {
                let what = origin.branch.as_deref().map_or_else(
                    || format!("--detach {} {}", quote(path), origin.commit),
                    |branch| format!("{} {branch}", quote(path)),
                );
                format!(
                    "wróci przez: git -C {} worktree add {what}",
                    quote(&origin.common_dir)
                )
            }
            (_, _, Restore::Command(command)) => format!("wróci przez: {command}"),
            _ => "odtworzy się samo, gdy będzie potrzebne".into(),
        };
        writeln!(out, "            {back}")?;
        if let Some(kept) = kept(&home, entry) {
            writeln!(out, "            zachowane pliki: {}", quote(&kept))?;
        }
    }
    if empty {
        writeln!(out, "Jeszcze nic nie zostało usunięte.")?;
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
