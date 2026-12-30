---
title: Disk cleaner for developers who run coding agents
description: Free, open source disk cleaner for developers. Finds git worktrees of coding agents, caches, old node_modules and Docker data. Removes only what is proven safe.
---

# Disk cleaner for developers who run coding agents

Free Space shows what fills your disk, why it is there, and what can safely go.

![A scan, the group of agent worktrees and a removal that frees 16.4 GB](assets/demo-light.gif#only-light){ .window }
![A scan, the group of agent worktrees and a removal that frees 16.4 GB](assets/demo-dark.gif#only-dark){ .window }

Free Space scans the whole disk and puts everything into a few groups. Blue ones can go: the program has proof that they can be restored and that nothing uses them. The rest is either your decision, with the reason written next to it, or something that should stay.

It was made for computers that run coding agents such as Claude Code, Codex and Cursor. Every task can leave a git worktree with its own dependencies and build files, and a few dozen of them [can take 80 GB](https://github.com/anthropics/claude-code/issues/63087). Free Space finds them, checks each one for work that is not pushed and saves files such as `.env` before anything goes.

It is free, open source and works offline.

[Install](install.md){ .md-button .md-button--primary }
[How verdicts are made](verdicts.md){ .md-button }

## What do you want to fix?

- [Coding agents left worktrees everywhere](guides/worktrees.md)
- [My Mac's disk is full](guides/mac-disk-full.md)
- [Docker takes too much space](guides/docker.md)
- [Old `node_modules`, `.venv` and `target` folders](guides/dependencies.md)

## What it finds

| Group | Examples |
|---|---|
| Work of coding agents | git worktrees, conversation history |
| Packages | npm, pnpm, Bun, uv and other caches, dependencies of old projects |
| Docker | build cache, volumes, unused images, stopped containers, virtual machines |
| Your files | photos, videos, music, documents, archives, downloads |
| Programs | ones not opened for three months, data and settings left by removed ones |
| The system | macOS and whatever the program may not read, so the total adds up |

## What works where

| | macOS | Linux | Windows |
|---|---|---|---|
| Scan and groups | yes | basic, home folder only | basic, home folder only |
| Proof that nothing uses a folder | yes | yes, [with exceptions](verdicts.md#programs-in-use) | not yet, so files and folders are never called safe |
| Removal | safe items | safe items | not for files and folders |
| Moving to the Trash | yes | not yet | not yet |

The window and the command line speak English and Polish.
