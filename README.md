<p align="center">
  <img src="docs/assets/icon.svg" width="112" alt="">
</p>

<h1 align="center">Free Space</h1>

<p align="center">
  A disk cleaner for developers who run coding agents.<br>
  See what fills your disk, why it is there, and what can safely go.
</p>

<p align="center">
  <a href="https://github.com/vstorm-co/free-space/actions/workflows/ci.yml"><img src="https://github.com/vstorm-co/free-space/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://vstorm-co.github.io/free-space/"><img src="https://img.shields.io/badge/docs-vstorm--co.github.io-2456E6" alt="Documentation"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-2456E6" alt="Apache-2.0"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/demo-dark.gif">
    <img src="docs/assets/demo-light.gif" alt="Free Space scans the disk, opens the group of agent worktrees and frees 16.4 GB">
  </picture>
</p>

Claude Code, Codex and Cursor leave git worktrees behind, each with its own `node_modules` or `target`. Package managers keep every version they ever downloaded, and Docker keeps volumes of projects you closed last year. Free Space scans the whole disk, puts everything into a few groups and tells you which of them come back on their own.

## How it decides

<p align="center">
  <img src="docs/assets/verdicts.svg" alt="Three questions: can it be restored, is it free of your work, is nothing using it. Three times yes is safe, a doubt is your decision, and what is in use stays.">
</p>

- **Every verdict has evidence.** When proof is missing, the item becomes your decision, never a guess.
- **Git worktrees are checked for real work**: unsaved changes, commits that exist only there, ignored files such as `.env`.
- **Docker is listed piece by piece**: volumes that look like databases, images only stopped containers need, build cache.
- **The number is honest.** Files that share blocks do not free their full size, so the window shows what will certainly come back.

## Nothing goes without your say

<table>
  <tr>
    <td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/confirm-dark.png">
    <img src="docs/assets/confirm.png" alt="The confirmation: 8 items, how much will come back and which files are saved first">
  </picture>
    </td>
    <td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/cards-dark.png">
    <img src="docs/assets/cards.png" alt="A card with a folder, pulled to the left for the Trash">
  </picture>
    </td>
  </tr>
  <tr>
    <td valign="top"><b>Safe items</b> are checked again right before deleting. Files that exist nowhere else, such as <code>.env</code>, are copied to a separate folder first.</td>
    <td valign="top"><b>Everything else</b> is up to you, one card at a time: left for the Trash, right to keep.</td>
  </tr>
</table>

## Guides

- [Clean up git worktrees left by coding agents](https://vstorm-co.github.io/free-space/guides/worktrees/)
- [Mac disk full? What developers can safely delete](https://vstorm-co.github.io/free-space/guides/mac-disk-full/)
- [Docker takes too much disk space](https://vstorm-co.github.io/free-space/guides/docker/)
- [Delete old `node_modules`, `.venv` and `target` folders](https://vstorm-co.github.io/free-space/guides/dependencies/)

## Status

Free Space works on macOS, Windows and Linux. It scans the disk that holds your home folder. On Windows and Linux it only shows what is outside the home folder. On Linux it keeps every folder that a running Docker container works on. With containers it cannot check, such as those of Kubernetes, it calls nothing safe. On Windows it calls no folder safe while WSL 2 or Docker Desktop runs, because programs there can work in a folder unseen. The window and the command line speak English and Polish.

## Install

Installers for each release are on the [releases page](https://github.com/vstorm-co/free-space/releases). Until the first one is out, build it:

```bash
git clone https://github.com/vstorm-co/free-space.git
cd free-space/app
pnpm install
pnpm tauri build --bundles app   # target/release/bundle/macos/Free Space.app
```

This needs Rust 1.90 or newer, Node.js 22 or newer and pnpm. [Installation](https://vstorm-co.github.io/free-space/install/) covers Full Disk Access and the other systems.

## Command line

```bash
cargo run --release -p freespace-cli -- scan      # read-only
cargo run --release -p freespace-cli -- clean     # choose from the safe items, confirm, remove
cargo run --release -p freespace-cli -- history   # what was removed and how to bring it back
```

## Documentation

[vstorm-co.github.io/free-space](https://vstorm-co.github.io/free-space/): how verdicts are made, what happens during removal, the architecture and how releases are signed.

Contributing: [CONTRIBUTING.md](CONTRIBUTING.md). Vulnerabilities: [SECURITY.md](SECURITY.md).

## License

[Apache-2.0](LICENSE). Made at [Vstorm](https://vstorm.co).
