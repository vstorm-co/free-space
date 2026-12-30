---
title: How Free Space decides what is safe to delete
description: "The checks behind each verdict: restorable, not in use, no work that exists only there. Rules for git worktrees, dependencies, caches, programs and leftovers."
---

# How verdicts are made

One rule stands above the others: **missing evidence never means safe.** A check that failed or could not be done turns an item into a question.

An item is safe when all of this is true:

1. It is a known kind.
2. A command, or the program that made it, brings it back.
3. No running program uses it.
4. There is no sign of work that exists only there.

![Three times yes is safe, a doubt is your decision, and what is in use stays](assets/verdicts.svg)

## Programs in use

A folder is in use when a running program has a file open in it, works in it or was started from it. This is asked during the scan and twice more during a removal. Programs of other users are not visible.

On Linux a folder is also in use when something is mounted in it or when it is mounted somewhere else.

What a container has open is usually hidden. So while a Docker container runs, every folder mounted in it is in use, with everything inside: mount a project and its `node_modules` stays, mount the whole disk, as some monitoring tools do, and nothing on it is safe. Docker says which containers are its own; which folders are mounted is read from Docker and from Linux itself, so links, renamed folders and volumes made of a folder count too. Folders mounted only in stopped containers are not in use.

On Windows programs of other users count too.

Usage stays unknown, and nothing is called safe, when:

- on Windows, WSL 2, Docker Desktop or another virtual machine runs, because a program inside can work in a folder unseen,
- a container cannot be checked: Docker does not answer you without `sudo`, `--no-docker` is set, or the container belongs to something else, such as Podman started as root, containerd or Kubernetes,
- one of your programs does not let anyone read what it has open; the login session, keepers of keys and the window manager are known exceptions,
- the system hides processes (`hidepid`),
- Free Space itself runs in a container, where programs outside are invisible.

## Worktrees

A git worktree is safe when it has no changes and no untracked files, its commit is on a remote branch, nothing changed in it for 2 days and no program has it open. Unsaved changes, commits that exist only there, a merge in progress or a lock mean it stays. Submodules, other repositories inside and commits known only to a local branch make it a question.

Git does not report ignored files, so Free Space looks for them itself. Files that cannot be recreated, such as `.env`, are [saved before removal](removal.md).

## Dependencies

`node_modules`, `.venv` and Rust `target` folders are considered when their project has not changed for 21 days. They are safe when a lock file, or `Cargo.toml` for Rust, says how to bring them back.

## Packages and caches

These come from a [list of known folders](https://github.com/vstorm-co/free-space/blob/main/crates/rules/rules.toml) with the program that owns each one. A cache in use stays. One that is expensive to download again, such as AI models, is a question. So is one that may hold something of your own, such as an emulator or a Conda environment. Stores with their own way of tidying up, such as Podman, Lima, OrbStack and Flatpak, always stay.

## Folders with a dot, and other leftovers

Programs leave folders like `.something` behind when they are removed. Free Space looks for an owner among installed programs, commands and package managers. Not finding one is weak evidence, so a leftover is always a question. If the name resembles an installed program or one of your projects, it says which. Folders such as `.ssh`, `.gnupg` and `.aws` are never offered.

## Programs and projects

Last use of a program is the newest of what Spotlight recorded and the dates of its settings and caches. For a project it is the last change or commit. After 90 days both become a question; before that they stay.

## Your own files

Photos, videos, music, documents, archives and downloads are always your decision. A folder belongs to a group when most of what fills it is of that kind.
