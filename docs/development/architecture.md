# Architecture

```text
app/src          the page: React, TypeScript, Tailwind
app/src-tauri    commands for the page, one scan or removal at a time
crates/cli       the freespace command
crates/clean     removal, saved files, journal, recovery
crates/rules     detectors and rules.toml
crates/verdict   evidence to verdict, pure logic
crates/scan      parallel disk walk, one adapter per system
```

## From disk to list

1. `scan` walks the disk in parallel. On macOS it uses `getattrlistbulk`, which returns names, sizes and shared blocks for many files in one call. In our measurement this took about 40% less time than the usual file calls.
2. `rules` runs detectors over the tree. Each finds candidates of one kind and collects evidence: how to restore it, who uses it, reasons to keep it, doubts.
3. `verdict` turns evidence into safe, decide or keep.
4. What no detector claimed is reported too, so sizes add up to the used space. Each byte belongs to one item.

## Between the page and the core

The page sends a scan number and item ids. Paths come only from the scan the core made itself, so a broken page cannot name a folder to delete. Answers are validated with zod; an unknown value is an error, not a guess.

## Why these tools

The scan was written in Rust, Go and C++ and measured on 980,000 files. The languages were within the noise of each other and the system call decided the speed. Rust was chosen for the rest: the compiler insists that every verdict is handled, which matters in a program that deletes files. Tauri keeps the window in the same process and the app near 12 MB.

## Other systems

Scanning works through a portable adapter.

On Linux the list of open files comes from `/proc`, in `crates/rules/src/proc.rs`. It counts only when every process that could matter was read; the exceptions are listed there with their reasons. Paths of processes in containers and sandboxes are translated through their mounts. How much space is certain to come back is told only on ext4 and tmpfs, because others may share blocks between files without showing it.

On Windows the list is missing. Until it exists, usage is unknown there and no file or folder is called safe.
