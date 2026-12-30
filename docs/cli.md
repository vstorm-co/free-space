---
title: Command line disk cleaner for developers
description: "Scan the disk, remove safe items and see the history from a terminal, with JSON output for scripts and coding agents."
---

# Command line

The `freespace` command uses the same core as the window.

```bash
cargo install --git https://github.com/vstorm-co/free-space freespace-cli
```

Output is in English. Add `--language pl` to any command for Polish; `--json` is the same in both.

## `freespace scan`

Scans the disk and changes nothing.

| Option | Effect |
|---|---|
| `--all` | list small items one by one |
| `--json` | print the full evidence for each item |
| `--no-docker` | do not ask Docker; on Linux nothing is safe then while its containers run |
| `--home <folder>` | work on another home folder |

## `freespace clean`

Shows the safe items, lets you choose, asks for confirmation and removes them. Pass folders to skip the choice:

```bash
freespace clean ~/.codex/worktrees/task-12
```

`--yes` skips the confirmation and works only with folders given by name. An item that is not safe is refused either way.

## `freespace history`

Lists what was removed, when, and how to bring it back.
