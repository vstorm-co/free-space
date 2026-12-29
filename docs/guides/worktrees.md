---
title: Clean up git worktrees left by Claude Code, Codex and Cursor
description: Find leftover git worktrees from coding agents, see how much disk space they take, and remove them without losing unpushed commits or .env files.
---

# Clean up git worktrees left by coding agents

Coding agents work in parallel by giving each task its own git worktree. The code in it is small. What the agent installs and builds there is not: every worktree can get its own `node_modules`, `.venv` or `target`.

**The short answer:** list worktrees with `git worktree list`, check each one for changes, commits that are not on a remote and ignored files, then run `git worktree remove`. Git does not warn you about ignored files, so copy `.env` out first. [Free Space](../index.md) does these checks for every repository in your home folder at once.

## How big it gets

Reports from people who use agents every day:

- [27 leftover worktrees, 80 GB](https://github.com/anthropics/claude-code/issues/63087)
- [764 detached worktrees, about 36 GB, with 220 MB of disk left](https://github.com/anthropics/claude-code/issues/58914)
- [48 worktrees and 46 stale branches, 11 GB](https://github.com/anthropics/claude-code/issues/55435)

## Where agents keep them

| Agent | Folder | Its own cleanup |
|---|---|---|
| Claude Code | `.claude/worktrees/` in the repository | Asks when a session ends and [removes old worktrees of subagents](https://code.claude.com/docs/en/worktrees#clean-up-worktrees) that hold no work. Runs with `-p` are not cleaned up. |
| Codex | `~/.codex/worktrees/` | [Keeps the 15 most recent](https://developers.openai.com/codex/app/worktrees) by default and saves a snapshot before deleting. |
| Cursor | a folder of its own, outside the repository | Deletes older ones above [a limit you can set](https://cursor.com/docs/configuration/worktrees). |

Worktrees that you or a script made with `git worktree add` can be anywhere, and nobody cleans those up.

## Remove one by hand

Run this in the main repository, with the path of the worktree in place of `../task`:

```bash
# every worktree of this repository
git worktree list
# changes, and ignored files marked with !!
git -C ../task status --short --ignored
# commits that are on no remote
git -C ../task log --oneline HEAD --not --remotes
# its size
du -sh ../task

git worktree remove ../task
```

`git worktree prune` does something else: it forgets worktrees whose folder is already gone. It frees almost nothing.

## What you can lose

- **Ignored files.** `git worktree remove` refuses to delete a worktree with changed or untracked files, but it says nothing about ignored ones. A `.env` that exists only there is gone. Claude Code's own cleanup [does not count ignored files either](https://code.claude.com/docs/en/worktrees#clean-up-worktrees).
- **Commits without a branch.** Codex works on a detached `HEAD`. After the worktree is removed, no branch points to commits made there, and git deletes them some time later.
- **Work in progress.** An agent may only be pausing between two commands.

## With Free Space

Free Space finds worktrees in your whole home folder, whichever tool made them, and sorts them into three groups:

| Result | When |
|---|---|
| **You can remove** | no changes, the commit is on a remote, nothing changed for 2 days and no program has it open |
| **You decide** | for example, commits only on a local branch |
| **Stays** | unsaved changes, commits that exist only there, a merge in progress, a lock |

It checks again right before removal and [saves files such as `.env`](../removal.md) to a separate folder. The command line does the same for a single folder:

```bash
freespace clean ~/.codex/worktrees/task-12
```

[Install Free Space](../install.md){ .md-button .md-button--primary }

## Make new worktrees smaller

- **Share packages.** pnpm and uv keep one copy of each package and link or clone it into projects, so ten worktrees do not need ten full copies.
- **Share Rust builds.** Point `CARGO_TARGET_DIR` at one folder for all worktrees of a repository. Builds then wait for each other.
- **Push early.** A worktree whose commit is on a remote is easy to prove safe.
- **Shorten the wait.** In Claude Code, [`cleanupPeriodDays`](https://code.claude.com/docs/en/settings-reference#cleanupperioddays) sets when old subagent worktrees go. It also sets how long session history is kept.
