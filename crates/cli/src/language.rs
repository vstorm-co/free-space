//! The language of everything printed for people. `--json` is the same in all of them.

use std::{borrow::Cow, sync::OnceLock};

use clap::ValueEnum;
use freespace_rules::{Candidate, Kind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Language {
    En,
    Pl,
}

static CHOSEN: OnceLock<Language> = OnceLock::new();

/// Called once, before anything is printed.
pub(crate) fn choose(language: Language) {
    // A second call cannot happen: `main` is the only caller.
    let _ = CHOSEN.set(language);
}

pub(crate) fn language() -> Language {
    CHOSEN.get().copied().unwrap_or(Language::En)
}

/// Formats the text in the chosen language: English first, then Polish.
macro_rules! say {
    ($en:literal, $pl:literal $(, $arg:expr)* $(,)?) => {
        match $crate::language::language() {
            $crate::language::Language::En => format!($en $(, $arg)*),
            $crate::language::Language::Pl => format!($pl $(, $arg)*),
        }
    };
}
pub(crate) use say;

/// A name or reason that comes from the rules.
pub(crate) fn rule_text(text: &str) -> Cow<'_, str> {
    match language() {
        Language::En => Cow::Borrowed(text),
        Language::Pl => freespace_rules::polish(text),
    }
}

/// Folders and programs keep their own names, whatever these are.
pub(crate) fn name(candidate: &Candidate) -> Cow<'_, str> {
    match candidate.kind {
        Kind::Known | Kind::Docker | Kind::System => rule_text(&candidate.name),
        _ => Cow::Borrowed(&candidate.name),
    }
}
