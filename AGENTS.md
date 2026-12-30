# AGENTS.md: Free Space

Instructions for coding agents in this repository. `CLAUDE.md` links here; edit this file, not a second copy.

## What this is

A desktop app and a command line program that scan the disk, group everything on it and remove what is proven safe. Rust core, Tauri 2 window, React, TypeScript and Tailwind page.

**This program deletes people's files.** When a choice is between finding more and being sure, be sure.

## Rules that do not bend

- **Missing evidence never means safe.** A check that failed, timed out or does not exist on this system adds a `Doubt`; it is never skipped silently.
- **Only `Verdict::Safe` can be deleted**, with one exception: Docker volumes and images (`crates/clean/src/erase.rs`), which have no Trash. They need a confirmation of their own, must be unchanged since the scan and unused by any container, also a stopped one, and Docker is never forced. Everything else the user decides on can only be moved to the Trash (`crates/clean/src/discard.rs`), and only when nothing uses it and nothing was written to it since the scan. The page sends a scan number and item ids, never paths. The core looks the items up again.
- **Never try removal on real files.** Tests use `tempfile`. To try the window, start the app with `HOME` set to a made-up folder and `DOCKER_HOST=unix:///nonexistent.sock`; without the second one it sees the real Docker.
- **Do not reorder the removal steps** (recheck, journal, set aside, second check, save files, delete) without reading `docs/removal.md` and extending `crates/clean/tests`.
- Do not follow symlinks and do not leave the scanned path.
- No network access from the app: no telemetry, no update check.

## Where things are

| Path | Responsibility |
|---|---|
| `crates/scan` | parallel disk walk, one adapter per system in `src/list` |
| `crates/verdict` | evidence to verdict; pure logic, no input or output |
| `crates/rules` | detectors, one file per kind, and the rule data in `rules.toml` |
| `crates/clean` | removal, saved files, journal, recovery |
| `crates/cli` | the `freespace` command |
| `app/src-tauri` | commands for the page; one scan or removal at a time |
| `app/src/core` | zod schema of the core's answers, grouping |
| `app/src/core/i18n` | the window's texts, one file per language; `en.ts` sets the shape |
| `crates/rules/locales` | names used by the rules in other languages, shared by the window and the command line |
| `app/src/views`, `app/src/ring` | the list and the ring |

Dependencies point one way: `app` and `cli` use `clean`, `clean` uses `rules`, `rules` uses `verdict` and `scan`.

## Common changes

- **New known folder:** add it to `crates/rules/rules.toml` with an English name, and the Polish one to `crates/rules/locales/pl.json`. No code.
- **New language:** a file next to `pl.ts`, a dictionary next to `pl.json`, a line in `app/src/core/i18n/index.ts`, and a variant of `Language` in `crates/cli/src/language.rs`. The compiler points at what is missing.
- **New detector:** a file in `crates/rules/src`, a test in `crates/rules/tests/analyse.rs`, and a case in `every_byte_belongs_to_exactly_one_candidate` if it changes who owns bytes.
- **New `Hold`, `Doubt`, `Kind` or `Topic`:** also `app/src/core/schema.ts`, `app/src/core/i18n`, `app/src/core/groups.ts` and `crates/cli/src/text.rs`. The page rejects answers it does not know.
- **New system adapter:** open files in `crates/rules/src/machine.rs` (Linux: `proc.rs`), listing in `crates/scan/src/list`.

## Docs site

Guides in `docs/guides` answer one question each, the way people search for it, and start with a short answer. Every page has its own `title` and `description`. Say only what the app does today, link the source of every number, and update `docs/llms.txt` when a page is added. `overrides/main.html` makes the link preview and the structured data.

## Checks

Run what the change touches; run all of it before a pull request.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && pnpm check && pnpm vitest run
uvx --with-requirements requirements-docs.txt mkdocs build --strict
```

Compiling `app/src-tauri` needs `app/dist` to exist; `pnpm build` makes it. CI repeats the Rust checks on macOS, Windows and Linux, so code behind `cfg(target_os)` has to compile without warnings on all three.

`pnpm dev` in `app/` shows the page in a browser with made-up data from `src/demo.ts`.

## Style

- `unwrap` and `expect` are denied outside tests. Every `unsafe` block says why it is sound.
- Validate the core's answers with zod at the boundary; no casts around it.
- Comments say why, not what. No speculative options or unused parameters.
- User texts: short and plain, no jargon, always in English and Polish. The window keeps them in `app/src/core/i18n`, the command line in `say!(english, polish)`.
- Code, comments and docs: English.
- One window. No tabs, no sidebar. Animations respect `prefers-reduced-motion`.

## Git

Branch from `main`, open a pull request, squash merge. The title is the commit message: `feat(rules): find old simulator runtimes`. Add a line to `CHANGELOG.md` when users notice the change. Never commit certificates, keys or `.env` files. Releasing: `docs/development/releasing.md`.
