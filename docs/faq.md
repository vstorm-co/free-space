---
title: Questions and answers
description: Is Free Space free, what does it delete, does it send data anywhere, and how it differs from disk maps, cache cleaners and git commands.
---

# Questions and answers

## What is Free Space?

A free, open source desktop app and command line program that shows what fills a disk and what can safely go. It knows the things that pile up on a developer's computer: git worktrees of coding agents, package caches, dependencies of old projects and Docker. It also groups photos, videos, downloads and programs.

## Is it safe?

It deletes only what it can prove safe: the item can be restored, nothing uses it and there is no sign of work that exists only there. A check that fails turns the item into a question. Everything is checked again right before removal. [How verdicts are made](verdicts.md) lists the rules.

## Can it remove worktrees of Claude Code, Codex and Cursor?

Yes, and those made by hand. It looks for git worktrees in the whole home folder, not for the folders of one tool. [More about worktrees](guides/worktrees.md).

## Does it make coding agents faster?

It does not change how agents work. It gives back the disk space they use and keeps finished worktrees from piling up.

## How is it different from other tools?

| Kind of tool | What it answers | What Free Space adds |
|---|---|---|
| Disk map | what is big | whether it can go, and why |
| Cache cleaner | which known folders to empty | checks for unpushed commits, open files and shared data |
| `git worktree remove` | nothing; removes one worktree | finds all of them and saves ignored files such as `.env` |
| `docker system prune` | nothing; removes what Docker does not use | what a volume holds and which project made it |

## Does it send anything anywhere?

No. There is no telemetry, no account and no update check. It works offline.

## Which systems does it work on?

macOS 12 or newer, Windows and Linux. It scans the disk that holds your home folder. On Windows and Linux it only shows what is outside the home folder and never removes it. [What works where](index.md#what-works-where) lists the differences.

## How much does it cost?

Nothing. The code is on [GitHub](https://github.com/vstorm-co/free-space) under Apache-2.0.

## Who makes it?

[Vstorm](https://vstorm.co), a company that builds AI agents.
