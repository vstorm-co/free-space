# Contributing

Thanks for looking. Free Space deletes files, so the bar for "this is safe" is high and the rest is ordinary.

1. For anything larger than a fix, open an issue first and say how the program could prove the item is safe.
2. Branch from `main` and keep the change to one subject.
3. Add tests. New behaviour needs one that fails without the change; a bug needs a regression test.
4. Run the checks listed in [AGENTS.md](AGENTS.md#checks). They are the same ones CI runs.
5. Open a pull request. The title becomes the commit message.

Many useful changes need no code: a new cache or tool is a few lines in [`rules.toml`](crates/rules/rules.toml).

Never test removal on your own files. [AGENTS.md](AGENTS.md#rules-that-do-not-bend) explains how to start the app on a made-up home folder.

By contributing you agree that your work is licensed under [Apache-2.0](LICENSE).
