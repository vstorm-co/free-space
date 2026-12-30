<p align="center">
  <img src="docs/assets/icon.svg" width="112" alt="">
</p>

<h1 align="center">Free Space</h1>

<p align="center">
  See what fills your disk, why it is there, and what can safely go.
</p>

<p align="center">
  <a href="https://github.com/vstorm-co/free-space/actions/workflows/ci.yml"><img src="https://github.com/vstorm-co/free-space/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://vstorm-co.github.io/free-space/"><img src="https://img.shields.io/badge/docs-vstorm--co.github.io-2456E6" alt="Documentation"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-2456E6" alt="Apache-2.0"></a>
</p>

![The Free Space window: a ring of everything on the disk, with the removable part in blue](docs/assets/window.png)

Coding agents leave worktrees behind, package managers keep every version they ever downloaded, and Docker keeps volumes of projects you closed last year. Free Space scans the whole disk, puts everything into a few groups and tells you which of them come back on their own.

- **Every verdict has evidence.** An item is safe only when it can be restored and nothing uses it. When proof is missing, it becomes your decision.
- **Git worktrees are checked for real work**: unsaved changes, commits that exist only there, ignored files such as `.env`.
- **Docker is listed piece by piece**: volumes that look like databases, images only stopped containers need, build cache.
- **The number is honest.** Files that share blocks do not free their full size, so the window shows what will certainly come back.
- **Removal checks again** right before deleting, and copies files that exist nowhere else to a separate folder first.

## Status

Version 0.1 works on macOS and Linux; on Linux it looks at the home folder only and keeps every folder that a running Docker container works on. With containers it cannot check, such as those of Kubernetes, it calls nothing safe. The Windows build scans, but it cannot tell yet whether a program is using a folder, so it never calls a file or folder safe. The window and the command line speak English and Polish.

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
