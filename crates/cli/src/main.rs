//! `freespace`: shows what could be removed and removes what is safe and confirmed.

mod clean;
mod language;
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

use language::{Language, say};

#[derive(Parser)]
#[command(
    name = "freespace",
    version,
    about = "Shows what takes up space and removes what is safe"
)]
struct Cli {
    /// Language of the output
    #[arg(long, global = true, value_enum, default_value = "en")]
    language: Language,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Scan the whole disk. Removes nothing.
    Scan {
        /// Another home folder. Only this folder is scanned.
        #[arg(long)]
        home: Option<PathBuf>,
        /// Print the result as JSON
        #[arg(long)]
        json: bool,
        /// Do not ask Docker. On Linux nothing is safe then while its containers run.
        #[arg(long)]
        no_docker: bool,
        /// List every small item too
        #[arg(long)]
        all: bool,
    },
    /// Remove the safe items you choose and confirm.
    Clean {
        /// Folders to remove. Without them the program shows a list and asks.
        paths: Vec<PathBuf>,
        /// Another home folder
        #[arg(long)]
        home: Option<PathBuf>,
        /// Do not ask Docker. On Linux nothing is safe then while its containers run.
        #[arg(long)]
        no_docker: bool,
        /// Skip the confirmation. Needs folders named.
        #[arg(long, requires = "paths")]
        yes: bool,
    },
    /// Show what was removed and how to bring it back.
    History {
        /// Another home folder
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
    let cli = Cli::parse();
    language::choose(cli.language);
    let result = match cli.command {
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
            eprintln!("{}", say!("Failed: {}", "Nie udało się: {}", e));
            ExitCode::FAILURE
        }
    }
}

fn home_or_default(home: Option<PathBuf>) -> io::Result<PathBuf> {
    home.or_else(env::home_dir).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            say!("the home folder is not known", "nie znam katalogu domowego"),
        )
    })
}

fn show(home: Option<PathBuf>, json: bool, no_docker: bool, all: bool) -> io::Result<()> {
    let home = home_or_default(home)?;
    let catalog = Catalog::built_in().map_err(io::Error::other)?;
    let machine = Machine::current(&home, !no_docker)?;

    let (root, options) = scan_root(&machine, &catalog);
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
