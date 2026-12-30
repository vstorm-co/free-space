# Changelog

## Unreleased

### Added

- Windows and Linux: the whole disk is scanned, not only the home folder. What is outside the home folder is shown and never offered.
- Windows: caches of Chrome, Edge, Brave and of programs built on Chromium, such as Slack. They can go when the program is closed.

### Fixed

- The blue part of the ring on the start screen shows the free share of the disk. Before, it was always the same size.

## 0.2.0

### Added

- Caches that Chromium keeps inside programs such as Slack, Obsidian and Codex, on macOS and Linux. They can go when the program is closed.
- `.next` and `.nuxt` of websites, and big dependencies and build files of projects you work on, as a question.
- Worktrees say which project they belong to, wherever they are. In those that stay, dependencies and big files are listed on their own.
- Big files and folders in projects that git does not keep, such as recordings and data, as a question.
- An older clone of a repository that you work on elsewhere, as a question.
- Build folders of Xcode, Gradle and Swift, and caches of mypy, Ruff, pytest, Turborepo and Parcel.
- Questions can be ticked in the list, next to what is safe. They go to the Trash. **By size** lists all of them from the biggest.
- The window shows the size of the disk, the used and free space, and how much would be free after what is ticked goes.
- Docker volumes and images that no container needs can be deleted, after a confirmation of their own.
- macOS: memory kept on the disk has its own row with a hint how to get the space back. Caches in the folder of the system and forgotten temporary files are a question.
- Windows and Linux: what you choose can go to the Recycle Bin or the Trash. What the Recycle Bin cannot take stays, instead of being deleted for good.
- Your folders of 1 GB or more are also listed in parts, with the big files inside.
- An old project says whether the server has everything or what would be lost.
- An installer says when its program is already installed.
- More known folders: Swift packages, virtualenv, Corepack, Poetry, pnpm, GitHub CLI, Zen and ONNX Runtime for Rust.

### Changed

- A program is a question after 30 days without use instead of 90.
- Folders with files changed in the last 7 days say so.
- A folder cannot go to the Trash while something inside it has to stay.

### Fixed

- A cache of a program without a rule of its own could not be moved to the Trash.
- macOS: programs and caches looked used only because the system was showing a program's name or indexing files.
- A stopped Docker container without a name is shown by its number.

## 0.1.1

### Added

- About 30 more known folders, among them Gradle, NuGet, Cypress, Composer, ccache, sccache, pnpm, Poetry, Conda, Bazel, LM Studio, Android and Xcode. What cannot be proven restorable is a question.
- Windows: the app tells whether a program uses a folder, so it can call one safe and remove it. While WSL 2 or another virtual machine runs, usage stays unknown.
- Windows: sizes are the space taken on disk, folders that are only in the cloud are left alone, and data of programs is listed by program.
- Linux: programs from Flatpak and Snap are recognised, and the user's folders are found under their names in any language.

### Changed

- A scan of the whole disk on macOS takes about a fifth less time.
- Every copy of a known cache is found, not only the first one.

### Fixed

- Windows: every scan in the window ended with an error.
- Linux: data of Flatpak programs and Podman's images and volumes could look like leftovers of a removed program. They now stay.
- uv: its cache is a question when Python environments are linked to it, because they would stop working without it.

## 0.1.0

### Added

- Whole-disk scan that puts every used byte in one group: worktrees, package caches, project dependencies, Docker, programs, program data, photos, videos, downloads, leftovers and macOS.
- Verdicts with evidence: safe, decide, keep.
- Docker containers, volumes, images and build cache, listed separately.
- Removal of safe items with a second check, saved files, a journal and recovery after an interruption.
- Window with a ring and one list, in light and dark, with icons of programs, folders and files.
- Cards for the things only you can judge: pull left for the Trash, right to keep.
- Linux: safe items can be found and removed, because the program sees which folders are in use. Folders mounted in running Docker containers stay. Nothing is called safe while some programs cannot be checked, for example in containers of Podman started as root or of Kubernetes.
- `freespace` command: `scan`, `clean`, `history`.
- English and Polish, in the window and with `--language` on the command line.
- Quitting during a removal finishes the item in progress and leaves the rest alone.
