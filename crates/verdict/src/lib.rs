//! Turns evidence into a verdict. Pure logic: no disk, no processes, no clock.
//!
//! The rule behind every line: missing evidence never means "safe".

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How the content can come back after it is removed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "how", content = "command", rename_all = "snake_case")]
pub enum Restore {
    /// Programs download or rebuild it by themselves when they need it.
    Automatic,
    Command(String),
    /// It exists only here, or nothing shows otherwise.
    NotKnown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Usage {
    /// Checked: no running program has it open.
    Idle,
    InUse {
        by: Vec<String>,
    },
    NotChecked,
}

/// A reason that rules removal out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Hold {
    InUse {
        by: Vec<String>,
    },
    UnsavedChanges {
        files: usize,
    },
    CommitsOnlyHere,
    GitOperationInProgress,
    LockedWorktree,
    TrackedByGit,
    /// Data or a part of an installed program, which should clean it by itself.
    BelongsToProgram {
        program: String,
    },
    UsedLately {
        days: u32,
    },
    PartOfSystem,
    /// Somebody's folder in a place where this program never removes anything.
    OutsideHome,
    /// The system gives the space back by itself, at the latest when it starts again.
    UntilRestart,
    /// What is left of a place after everything named in it.
    ManySmallPieces,
}

/// A reason to ask the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Doubt {
    CannotBeRestored,
    UsageNotChecked,
    NotFullyRead,
    ChangedRecently {
        days: u32,
    },
    GitCheckFailed,
    /// Files marked `assume-unchanged`: git would not report edits in them.
    GitIgnoresChanges {
        files: usize,
    },
    CommitsOnlyInLocalBranch,
    /// Files in a project that git does not have, so the server does not have them either.
    FilesOnlyHere {
        files: usize,
    },
    HasSubmodules,
    OwnerNotFound,
    /// No program has this exact name, but this one starts with the same word.
    MayBelongToProgram {
        program: String,
    },
    /// A project of the user has the same name, so this may be its data.
    MayBelongToProject {
        path: PathBuf,
    },
    /// Other repositories or worktrees live inside.
    HoldsRepository,
    MayHoldSecrets {
        files: u32,
    },
    NotUsedFor {
        days: u32,
    },
    NoSignOfUse,
    CreatedAgo {
        days: u32,
    },
    /// Only stopped containers refer to it.
    UsedByStopped {
        containers: Vec<String>,
    },
    LooksLikeDatabase {
        engine: String,
    },
    LeftByProject {
        project: String,
    },
    /// Docker named it by itself, usually for a container that is long gone.
    Unnamed,
    /// A second clone of a repository that the user works on elsewhere.
    CopyOfProject {
        project: String,
    },
    /// Lies in a project, but git was not asked to keep it.
    NotInGit,
    /// Nothing uses it, but programs work in the folder around it.
    UsedAround {
        by: Vec<String>,
    },
    /// An installer of a program that is installed already.
    AlreadyInstalled {
        program: String,
    },
    /// Restorable, but at a price described by the rule.
    Costly {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Evidence {
    pub restore: Restore,
    pub usage: Usage,
    pub holds: Vec<Hold>,
    pub doubts: Vec<Doubt>,
    /// Files that exist only here and must be copied away before removal.
    pub save_first: Vec<PathBuf>,
}

impl Evidence {
    pub fn new(restore: Restore, usage: Usage) -> Self {
        Self {
            restore,
            usage,
            holds: vec![],
            doubts: vec![],
            save_first: vec![],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "verdict", rename_all = "snake_case")]
pub enum Verdict {
    Safe { save_first: Vec<PathBuf> },
    Decide { doubts: Vec<Doubt> },
    Keep { holds: Vec<Hold> },
}

pub fn judge(evidence: &Evidence) -> Verdict {
    let mut holds = evidence.holds.clone();
    let mut doubts = evidence.doubts.clone();
    match &evidence.usage {
        Usage::Idle => {}
        Usage::InUse { by } => holds.insert(0, Hold::InUse { by: by.clone() }),
        Usage::NotChecked => doubts.push(Doubt::UsageNotChecked),
    }
    if evidence.restore == Restore::NotKnown {
        doubts.push(Doubt::CannotBeRestored);
    }
    if !holds.is_empty() {
        Verdict::Keep { holds }
    } else if !doubts.is_empty() {
        Verdict::Decide { doubts }
    } else {
        Verdict::Safe {
            save_first: evidence.save_first.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command() -> Restore {
        Restore::Command("npm ci".into())
    }

    #[test]
    fn safe_needs_a_way_back_and_a_usage_check() {
        assert_eq!(
            judge(&Evidence::new(command(), Usage::Idle)),
            Verdict::Safe { save_first: vec![] }
        );
        assert_eq!(
            judge(&Evidence::new(Restore::NotKnown, Usage::Idle)),
            Verdict::Decide {
                doubts: vec![Doubt::CannotBeRestored]
            }
        );
        assert_eq!(
            judge(&Evidence::new(Restore::Automatic, Usage::NotChecked)),
            Verdict::Decide {
                doubts: vec![Doubt::UsageNotChecked]
            }
        );
    }

    #[test]
    fn a_hold_beats_every_doubt() {
        let mut evidence = Evidence::new(
            Restore::NotKnown,
            Usage::InUse {
                by: vec!["node".into()],
            },
        );
        evidence.holds.push(Hold::UnsavedChanges { files: 3 });
        assert_eq!(
            judge(&evidence),
            Verdict::Keep {
                holds: vec![
                    Hold::InUse {
                        by: vec!["node".into()]
                    },
                    Hold::UnsavedChanges { files: 3 }
                ]
            }
        );
    }

    #[test]
    fn any_single_doubt_prevents_safe() {
        for doubt in [
            Doubt::NotFullyRead,
            Doubt::GitCheckFailed,
            Doubt::HasSubmodules,
            Doubt::CommitsOnlyInLocalBranch,
            Doubt::ChangedRecently { days: 0 },
        ] {
            let mut evidence = Evidence::new(command(), Usage::Idle);
            evidence.doubts.push(doubt.clone());
            assert_eq!(
                judge(&evidence),
                Verdict::Decide {
                    doubts: vec![doubt]
                }
            );
        }
    }

    #[test]
    fn safe_carries_the_files_to_copy_away() {
        let mut evidence = Evidence::new(command(), Usage::Idle);
        evidence.save_first.push("backend/.env".into());
        assert_eq!(
            judge(&evidence),
            Verdict::Safe {
                save_first: vec!["backend/.env".into()]
            }
        );
    }
}
