# Free Space

See what fills your disk, why it is there, and what can safely go.

![The window after a scan: a ring of everything on the disk, with the removable part in blue](assets/window.png){ .window }

Free Space scans the whole disk and puts everything into a few groups. Blue ones can go: the program has proof that they can be restored and that nothing uses them. The rest is either your decision, with the reason written next to it, or something that should stay.

It was made for computers that run coding agents, where worktrees, dependencies and containers pile up quickly. Photos, videos, downloads and programs you no longer open are grouped too.

[Install](install.md){ .md-button .md-button--primary }
[How verdicts are made](verdicts.md){ .md-button }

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

| | macOS | Windows and Linux |
|---|---|---|
| Scan and groups | yes | basic |
| Proof that nothing uses a folder | yes | not yet, so files and folders are never called safe |
| Removal | safe items | not for files and folders |

The window and the command line speak English and Polish.
