---
title: Mac disk full? What developers can safely delete
description: What fills a developer's Mac, which folders come back on their own, which only you can judge, and why free space sometimes does not grow after deleting.
---

# Mac disk full? What developers can safely delete

**The short answer:** start with package caches, Xcode's DerivedData, dependencies of projects you no longer open, Docker build cache and leftover git worktrees. All of these can be made again. Leave Docker volumes, AI models and folders you do not recognise until you have looked inside.

## What comes back on its own

| What | Where | Comes back |
|---|---|---|
| Xcode build files | `~/Library/Developer/Xcode/DerivedData` | on the next build |
| npm cache | `~/.npm/_cacache` | on the next install |
| Bun, Yarn, uv and pip caches | `~/.bun/install/cache`, `~/Library/Caches/Yarn`, `~/.cache/uv`, `~/Library/Caches/pip` | on the next install |
| Cargo and Go packages | `~/.cargo/registry`, `~/go/pkg/mod` | on the next build |
| Gradle packages | `~/.gradle/caches` | on the next build |
| Homebrew downloads | `~/Library/Caches/Homebrew` | when needed |
| [Dependencies of old projects](dependencies.md) | `node_modules`, `.venv`, `target` | after an install or a build |
| [Docker build cache](docker.md) | inside Docker | on the next image build |
| [Worktrees of coding agents](worktrees.md) | `.claude/worktrees`, `~/.codex/worktrees` | with `git worktree add`, if the work is pushed |

Close the program that uses a folder before you delete it.

## What needs a look first

- **Docker volumes** can hold the only copy of a database.
- **AI models** in `~/.ollama/models` and `~/.cache/huggingface` can be downloaded again, but slowly, and some disappear from the internet.
- **Maven's `~/.m2/repository`** may hold libraries built only on your computer.
- **Conversation history** of Claude Code and Codex, in `~/.claude/projects` and `~/.codex/sessions`, does not come back.
- **iPhone backups** may be the only ones you have.

## Why free space did not grow

- **Shared blocks.** APFS lets files share the same data. Several tools use this when they copy packages, so deleting one of ten copies may free nothing. `du` counts each copy in full.
- **Snapshots.** Time Machine keeps local snapshots, and deleted files stay in them until they expire. `tmutil listlocalsnapshots /` lists them.
- **The Trash.** Files in it still take up space.
- **Docker.** Its virtual disk may shrink later than its contents.

## Do not hand this to an agent with a shell

"Clean up my disk" is a short prompt with no way back. An agent that guesses wrong deletes for good. If you want help from one, let it read a report first: `freespace scan --json` changes nothing and lists the evidence for each item.

## With Free Space

[Free Space](../index.md) scans the disk and shows the same split: what you can remove, what you decide and what stays. The button shows only the space that will certainly come back, with shared blocks left out. Before each removal it checks again that nothing uses the folder.

It is free, open source and works offline.

[Install Free Space](../install.md){ .md-button .md-button--primary }
[How verdicts are made](../verdicts.md){ .md-button }
