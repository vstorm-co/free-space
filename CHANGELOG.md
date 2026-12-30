# Changelog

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
