---
title: Install Free Space on macOS, Windows or Linux
description: "Download Free Space or build it from source, and give it access to the whole disk on a Mac."
---

# Install

## Download

Installers are attached to each [release](https://github.com/vstorm-co/free-space/releases). If the list is empty, the first one is not out yet: [build it yourself](#build-it-yourself).

| System | File |
|---|---|
| macOS, Apple silicon | `FreeSpace-macos-arm64.dmg` |
| macOS, Intel | `FreeSpace-macos-x64.dmg` |
| Windows | `FreeSpace-windows-x64-setup.exe`, or the `.msi` for managed computers |
| Linux | `.deb`, `.rpm` or `.AppImage` |

`SHA256SUMS` in the same release lets you check the file. The [GitHub command line](https://cli.github.com) can also prove that it was built from this repository:

```bash
gh attestation verify FreeSpace-macos-arm64.dmg --repo vstorm-co/free-space
```

On a Mac, open the disk image and drag Free Space to Applications. macOS 12 or newer is needed.

## Give access to the whole disk

macOS hides the trash, mail, messages, photo library and data of other programs until you allow a program to read them. Free Space works without that, but counts them as one item, "macOS and data without access".

1. Press **Give access** in the window. System Settings opens on **Full Disk Access**.
2. Turn on **Free Space**. If it is not on the list, add it with **+**.
3. Open Free Space again and scan.

## Update

Free Space never connects to the internet, so it does not look for updates. Download the new version and replace the old one. Settings, history and saved files stay.

## Build it yourself

You need Rust 1.90 or newer, Node.js 22 or newer and pnpm. Linux also needs the [Tauri system packages](https://v2.tauri.app/start/prerequisites/#linux).

```bash
git clone https://github.com/vstorm-co/free-space.git
cd free-space/app
pnpm install
pnpm tauri build --bundles app
```

On a Mac the app is then in `target/release/bundle/macos`. On other systems leave out `--bundles app` to get the installers in `target/release/bundle`.

!!! note
    A build of your own is not signed with a certificate, so macOS treats each one as a new program and may ask for access again.

## Remove it

Move the app to the trash. The history of removals and the files it saved are in `~/Library/Application Support/Free Space`. Look there before you delete that folder: the saved files may be the only copies.
