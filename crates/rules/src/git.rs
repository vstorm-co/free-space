use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

const LIMIT: Duration = Duration::from_secs(60);

/// Runs git without optional locks, refreshing the index or running the
/// repository's own hooks and monitors.
fn git(dir: &Path, args: &[&str]) -> io::Result<Vec<u8>> {
    let mut command = crate::process::command("git");
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
    ] {
        command.env_remove(name);
    }
    command
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
            "-C",
        ])
        .arg(dir)
        .args(args);
    match crate::process::output(&mut command, LIMIT)? {
        (true, out) => Ok(out),
        (false, _) => Err(io::Error::other(format!("git {} failed", args[0]))),
    }
}

fn records(bytes: &[u8]) -> impl Iterator<Item = String> + '_ {
    bytes
        .split(|b| *b == 0)
        .filter(|r| !r.is_empty())
        .map(|r| String::from_utf8_lossy(r).into_owned())
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    /// Modified, staged and untracked files.
    pub changed: usize,
    /// Relative paths that git was told to ignore.
    pub ignored: Vec<PathBuf>,
}

pub(crate) fn status(dir: &Path) -> io::Result<Status> {
    // Every option is explicit because user settings could hide files.
    let out = git(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=all",
            "--ignored=matching",
            "--ignore-submodules=none",
        ],
    )?;
    Ok(parse_status(&out))
}

fn parse_status(out: &[u8]) -> Status {
    let mut status = Status::default();
    let mut records = records(out);
    while let Some(record) = records.next() {
        if let Some(path) = record.strip_prefix("!! ") {
            status.ignored.push(path.into());
            continue;
        }
        status.changed += 1;
        // A rename or copy is followed by the original path.
        if record.bytes().take(2).any(|b| b == b'R' || b == b'C') {
            records.next();
        }
    }
    status
}

/// Files whose edits git was told not to report.
pub(crate) fn unwatched_files(dir: &Path) -> io::Result<usize> {
    let out = git(dir, &["ls-files", "-v", "-z"])?;
    Ok(records(&out)
        .filter(|r| {
            let tag = r.as_bytes()[0];
            // `S` is skip-worktree: harmless in a sparse checkout, where the file is absent.
            tag.is_ascii_lowercase()
                || (tag == b'S' && r.get(2..).is_some_and(|p| dir.join(p).exists()))
        })
        .count())
}

pub(crate) fn has_tracked_files(repository: &Path, path: &Path) -> io::Result<bool> {
    let relative = path.strip_prefix(repository).map_err(io::Error::other)?;
    let pattern = format!(":(top,literal){}", relative.to_string_lossy());
    Ok(!git(repository, &["ls-files", "-z", "--", &pattern])?.is_empty())
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CommitHome {
    /// Reachable from a remote branch, as of the last fetch.
    Remote,
    LocalBranch,
    /// Only this worktree points to it.
    Nowhere,
}

pub(crate) fn commit_home(dir: &Path) -> io::Result<CommitHome> {
    let contains = |refs: &str| {
        git(
            dir,
            &[
                "for-each-ref",
                "--contains=HEAD",
                "--count=1",
                "--format=%(refname)",
                refs,
            ],
        )
        .map(|out| !out.is_empty())
    };
    if contains("refs/remotes")? {
        Ok(CommitHome::Remote)
    } else if contains("refs/heads")? {
        Ok(CommitHome::LocalBranch)
    } else {
        Ok(CommitHome::Nowhere)
    }
}

/// The private git folder of a linked worktree, or `None` for a submodule.
pub(crate) fn worktree_git_dir(worktree: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(worktree.join(".git")).ok()?;
    let target = worktree.join(text.strip_prefix("gitdir:")?.trim());
    (target.parent()?.file_name()? == "worktrees").then_some(target)
}

/// What is needed to bring a removed worktree back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeOrigin {
    /// The git folder shared by all worktrees of the repository.
    pub common_dir: PathBuf,
    pub commit: String,
    pub branch: Option<String>,
}

/// # Errors
/// Fails when `worktree` is not a linked worktree or git cannot read it.
pub fn worktree_origin(worktree: &Path) -> io::Result<WorktreeOrigin> {
    let text = |args: &[&str]| {
        let out = String::from_utf8(git(worktree, args)?).map_err(io::Error::other)?;
        Ok::<_, io::Error>(out.trim_end_matches('\n').to_owned())
    };
    let common_dir = worktree_git_dir(worktree)
        .and_then(|d| {
            Some(
                dunce::canonicalize(d)
                    .ok()?
                    .parent()?
                    .parent()?
                    .to_path_buf(),
            )
        })
        .ok_or_else(|| io::Error::other("not a linked worktree"))?;
    let branch = text(&["branch", "--show-current"])?;
    Ok(WorktreeOrigin {
        common_dir,
        commit: text(&["rev-parse", "HEAD"])?,
        branch: (!branch.is_empty()).then_some(branch),
    })
}

/// Makes git forget one worktree whose folder is already gone.
///
/// # Errors
/// Fails when something exists at `worktree`, because git would delete it.
pub fn forget_worktree(common_dir: &Path, worktree: &Path) -> io::Result<()> {
    if worktree.symlink_metadata().is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let path = worktree
        .to_str()
        .ok_or_else(|| io::Error::other("path is not UTF-8"))?;
    git(common_dir, &["worktree", "remove", "--", path]).map(drop)
}

pub(crate) fn operation_in_progress(git_dir: &Path) -> bool {
    [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "BISECT_LOG",
        "rebase-merge",
        "rebase-apply",
    ]
    .iter()
    .any(|name| git_dir.join(name).exists())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rename_counts_once_and_ignored_files_are_listed_apart() {
        let status = parse_status(b"R  new\0old\0 M file\0?? note.txt\0!! .env\0!! a b/\0");
        assert_eq!(status.changed, 3);
        assert_eq!(status.ignored, [PathBuf::from(".env"), "a b/".into()]);
    }
}
