---
title: Delete old node_modules, .venv and target folders safely
description: Find dependency and build folders of projects you no longer open, check that they can be restored, and get the disk space back.
---

# Delete old `node_modules`, `.venv` and `target` folders

**The short answer:** these folders are safe to delete when the project has a lock file and nothing is running from them. An install or a build brings them back.

## Find them

```bash
find ~ -type d \( -name node_modules -o -name .venv -o -name target \) -prune -exec du -sh {} + 2>/dev/null | sort -h
```

The command only lists. Two things to know about the result:

- `target` is a common name. Only a folder with a `CACHEDIR.TAG` file inside was made by a build tool such as Cargo.
- The sizes can be too high. pnpm, Bun and uv may share data between projects, and `du` counts it in each of them.

## Check before deleting

| Folder | Comes back when there is | With |
|---|---|---|
| `node_modules` | `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock` or `bun.lock` | `npm ci` or the same for your manager |
| `.venv` | `uv.lock`, `poetry.lock` or another lock file | `uv sync`, `poetry install` |
| `target` | `Cargo.toml` | `cargo build` |

Without a lock file you may get different versions than before.

A development server or an editor may be using the folder. `lsof +D <folder>` lists open files.

## With Free Space

[Free Space](../index.md) lists dependencies of projects that have not changed for 21 days. They are called safe only when a lock file, or `Cargo.toml` for Rust, says how to bring them back and no program has them open. The size it promises leaves out data shared with other projects.

[Install Free Space](../install.md){ .md-button .md-button--primary }
[Worktrees of coding agents](worktrees.md){ .md-button }
