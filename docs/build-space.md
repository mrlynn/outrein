# Keeping build folders small

Cargo puts what it builds in `src-tauri/target`. Every checkout and every worktree has its own, also the copies that Roost makes for Claude Code and Codex. A fresh one takes about 6 GB with the app and its tests, and 9 GB after all of `npm run check` (measured on Linux).

## What made them grow

In January 2027, one such folder on a Mac had reached 142 GB. About 74 GB of that was old object files of Outrein itself, from 411 builds. Most of the rest was notes for quick rebuilds, many of them out of use. Cargo's normal development build adds data for a debugger. On a Mac that data stays in the object files, so Rust keeps them, up to 0.7 GB for each build. Since Rust 1.88 their names differ each time, so a new build no longer replaces the old ones ([rust-lang/rust#161824](https://github.com/rust-lang/rust/issues/161824)).

Two things keep that from happening:

- [`.cargo/config.toml`](../.cargo/config.toml) turns debugger data off for development builds, so those files aren't kept. It holds for every command that runs inside a checkout. A panic still names its file and line. A backtrace names the functions, without line numbers.
- `npm run check` ends by deleting leftovers from the checkout's build folder when it ran a Rust check: such object files, and the notes for quick rebuilds of a set-up that wasn't built for two days. `npm run tidy-builds` does only that. The app and its libraries stay.

A worktree made from an older commit gets both once it has the newest `main`.

## One folder each, not a shared one

A shared build folder would save a few gigabytes for each worktree, but:

- builds would wait for each other when several assistants work at once;
- each worktree would replace the `target/debug/outrein` of the others, which Orbs and the scripts start by that path;
- Codex, when Roost starts it, can write only inside its own copy, so it couldn't build at all.

So remove a worktree when its work is done. Its build folder goes with it, both with `git worktree remove` and with **Remove the copy** in [Roost](roost.md).

## Using a debugger

```sh
CARGO_PROFILE_DEV_DEBUG=full OUTREIN_DEV_SIGN=off npm run tauri dev
```

This keeps object files again. `npm run tidy-builds` deletes those that are over two days old.
