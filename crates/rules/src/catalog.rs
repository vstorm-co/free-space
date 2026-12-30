use std::{
    collections::{HashMap, HashSet},
    fmt,
    path::{Path, PathBuf},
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
    /// Python environments may be made of links into it, and would break without it.
    #[serde(default)]
    pub environments: bool,
    /// The program that alone may tidy it up. Never offered for removal.
    pub owner: Option<String>,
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
    /// Big files in projects that git does not keep.
    OutsideGit,
    /// Memory of programs and of the system, kept on the disk.
    Memory,
    Temporary,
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
    /// A rule that names an owner and still says how to restore the content.
    Contradiction(String),
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(e) => write!(f, "invalid rule file: {e}"),
            Self::Contradiction(name) => write!(
                f,
                "rule must not have both an owner and a way back: {name:?}"
            ),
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

    /// Folders that nobody has to decide about, unless something is wrong with them.
    pub(crate) fn may_be_safe(&self, home: &Path) -> HashSet<PathBuf> {
        self.known
            .iter()
            .filter(|rule| rule.restore.is_some() && rule.cost.is_none())
            .flat_map(|rule| &rule.paths)
            .map(|path| home.join(path))
            .collect()
    }

    fn parse(text: &str) -> Result<Self, CatalogError> {
        let file: File = toml::from_str(text).map_err(CatalogError::Syntax)?;
        for rule in &file.known {
            if rule.owner.is_some() && (rule.restore.is_some() || rule.cost.is_some()) {
                return Err(CatalogError::Contradiction(rule.name.clone()));
            }
        }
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
    fn what_belongs_to_a_program_cannot_be_restorable() {
        let text = "[[known]]\nname = 'x'\npaths = ['x']\nowner = 'X'\nrestore = 'automatic'\n[owners]\nprotected = []\naliases = {}";
        assert!(matches!(
            Catalog::parse(text),
            Err(CatalogError::Contradiction(_))
        ));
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
