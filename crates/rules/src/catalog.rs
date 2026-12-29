use std::{
    collections::{HashMap, HashSet},
    fmt,
};

use freespace_verdict::Restore;
use serde::{Deserialize, Serialize};

const BUILT_IN: &str = include_str!("../rules.toml");

/// The rule data file, checked when loaded.
#[derive(Debug)]
pub struct Catalog {
    pub(crate) known: Vec<Known>,
    pub(crate) owners: Owners,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Known {
    pub name: String,
    pub paths: Vec<String>,
    restore: Option<String>,
    pub cost: Option<String>,
    #[serde(default)]
    pub topic: Topic,
}

/// What a candidate holds, for grouping on screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Topic {
    #[default]
    Packages,
    Tools,
    Models,
    History,
    Containers,
    Volumes,
    Images,
    StoppedContainers,
    Caches,
    PhoneBackups,
    Trash,
    Mail,
    Downloads,
    Videos,
    Photos,
    Audio,
    Documents,
    Archives,
}

impl Known {
    pub(crate) fn restore(&self) -> Restore {
        match self.restore.as_deref() {
            None => Restore::NotKnown,
            Some("automatic") => Restore::Automatic,
            Some(command) => Restore::Command(command.to_owned()),
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Owners {
    pub protected: HashSet<String>,
    pub aliases: HashMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    known: Vec<Known>,
    owners: Owners,
}

#[derive(Debug)]
pub enum CatalogError {
    Syntax(toml::de::Error),
    /// A path that is empty, absolute or climbs out of the home directory.
    UnsafePath(String),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(e) => write!(f, "invalid rule file: {e}"),
            Self::UnsafePath(path) => write!(f, "rule path must stay inside home: {path:?}"),
        }
    }
}

impl std::error::Error for CatalogError {}

impl Catalog {
    /// # Errors
    /// Fails when the built-in rule file is malformed, which a test rules out.
    pub fn built_in() -> Result<Self, CatalogError> {
        Self::parse(BUILT_IN)
    }

    fn parse(text: &str) -> Result<Self, CatalogError> {
        let file: File = toml::from_str(text).map_err(CatalogError::Syntax)?;
        for path in file.known.iter().flat_map(|k| &k.paths) {
            if path.split('/').any(|part| matches!(part, "" | "." | "..")) {
                return Err(CatalogError::UnsafePath(path.clone()));
            }
        }
        Ok(Self {
            known: file.known,
            owners: file.owners,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_rules_are_valid() {
        assert!(Catalog::built_in().unwrap().known.len() > 10);
    }

    #[test]
    fn rejects_paths_outside_home() {
        for path in ["", "/etc", "../other", "a/../../b"] {
            let text = format!(
                "[[known]]\nname = 'x'\npaths = ['{path}']\n[owners]\nprotected = []\naliases = {{}}"
            );
            assert!(
                matches!(Catalog::parse(&text), Err(CatalogError::UnsafePath(_))),
                "{path}"
            );
        }
    }
}
