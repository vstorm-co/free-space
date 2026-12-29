//! `freespace`: shows what could be removed and removes what is safe and confirmed.

mod clean;
mod text;

use std::{
    env,
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use freespace_rules::{Catalog, Machine, Report, analyse, data_dir, scan_root};
use freespace_scan::{SkipReason, Skipped, Space, scan, space};
use serde::Serialize;

#[derive(Parser)]
#[command(
    name = "freespace",
    version,
    about = "Pokazuje, co zajmuje miejsce, i usuwa to, co bezpieczne"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Skanuje cały dysk. Niczego nie usuwa.
    Scan {
        /// Inny katalog domowy. Skan obejmie tylko ten katalog.
        #[arg(long)]
        home: Option<PathBuf>,
        /// Wypisz wynik jako JSON
        #[arg(long)]
        json: bool,
        /// Nie pytaj Dockera
        #[arg(long)]
        no_docker: bool,
        /// Pokaż też każdą drobną pozycję osobno
        #[arg(long)]
        all: bool,
    },
    /// Usuwa bezpieczne pozycje, które wybierzesz i potwierdzisz.
    Clean {
        /// Foldery do usunięcia. Bez nich program pokaże listę i zapyta.
        paths: Vec<PathBuf>,
        /// Inny katalog domowy
        #[arg(long)]
        home: Option<PathBuf>,
        /// Nie pytaj Dockera
        #[arg(long)]
        no_docker: bool,
        /// Nie pytaj o potwierdzenie. Wymaga podania folderów.
        #[arg(long, requires = "paths")]
        yes: bool,
    },
    /// Pokazuje, co zostało usunięte i jak to przywrócić.
    History {
        /// Inny katalog domowy
        #[arg(long)]
        home: Option<PathBuf>,
    },
}

#[derive(Serialize)]
struct Output<'a> {
    schema: u32,
    home: &'a PathBuf,
    scanned_files: u64,
    scanned_bytes: u64,
    disk: Option<Space>,
    unreadable: Vec<&'a PathBuf>,
    skipped: Vec<&'a PathBuf>,
    #[serde(flatten)]
    report: &'a Report,
}

fn main() -> ExitCode {
    let result = match Cli::parse().command {
        Command::Scan {
            home,
            json,
            no_docker,
            all,
        } => show(home, json, no_docker, all).map(|()| true),
        Command::Clean {
            paths,
            home,
            no_docker,
            yes,
        } => home_or_default(home).and_then(|h| clean::run(&h, &paths, no_docker, yes)),
        Command::History { home } => home_or_default(home)
            .and_then(|h| clean::print_history(&h))
            .map(|()| true),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        // The reader of a pipe, such as `head`, may stop early.
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Nie udało się: {e}");
            ExitCode::FAILURE
        }
    }
}

fn home_or_default(home: Option<PathBuf>) -> io::Result<PathBuf> {
    home.or_else(env::home_dir)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "nie znam katalogu domowego"))
}

fn show(home: Option<PathBuf>, json: bool, no_docker: bool, all: bool) -> io::Result<()> {
    let home = home_or_default(home)?;
    let catalog = Catalog::built_in().map_err(io::Error::other)?;
    let mut machine = Machine::current(&home)?;
    machine.check_docker = !no_docker;

    let (root, options) = scan_root(&machine);
    let tree = scan(root, &options)?;
    let report = analyse(&tree, &machine, &catalog);
    let (unreadable, skipped): (Vec<&Skipped>, Vec<&Skipped>) = tree
        .skipped
        .iter()
        .partition(|s| matches!(s.reason, SkipReason::Unreadable(_)));
    let output = Output {
        schema: 1,
        home: &machine.home,
        scanned_files: tree.total().files,
        scanned_bytes: tree.total().allocated,
        disk: space(&machine.home).ok(),
        unreadable: unreadable.iter().map(|s| &s.path).collect(),
        // Our own folder is left out on purpose and is of no interest.
        skipped: skipped
            .iter()
            .map(|s| &s.path)
            .filter(|p| **p != data_dir(&machine.home))
            .collect(),
        report: &report,
    };

    let mut out = io::BufWriter::new(io::stdout().lock());
    if json {
        serde_json::to_writer_pretty(&mut out, &output)?;
        writeln!(out)?;
    } else {
        text::print(&mut out, &output, &machine, all)?;
    }
    out.flush()
}
