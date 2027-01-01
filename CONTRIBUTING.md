# Contributing to Outrein

Thanks for helping. Outrein is a native Mac app for open-weight local models: a chat, an agent harness, and a place to see how a model actually behaves on this machine. Small, well-tested changes are welcome.

Please read the [Code of Conduct](CODE_OF_CONDUCT.md). Questions belong in [GitHub Discussions](https://github.com/mrlynn/outrein/discussions) once they are enabled; until then, open an issue.

## Dev setup

You need macOS 13 or later, [Node 22+](https://nodejs.org), [Rust](https://rustup.rs) (stable), and Xcode Command Line Tools (`xcode-select --install`). A model server helps for a real chat: the built-in engine, [Ollama](https://ollama.com), [LM Studio](https://lmstudio.ai), MLX, or another OpenAI-compatible server.

```sh
git clone https://github.com/mrlynn/outrein.git
cd outrein
npm install
npm run tauri dev
```

If macOS asks for your password for saved keys after every build, see [docs/dev-signing.md](docs/dev-signing.md).

The marketing site lives in `site/`:

```sh
cd site
npm install
npm run dev        # http://localhost:3000
```

The database for a development build is the same as a release build: `~/Library/Application Support/com.outrein.app/outrein.db`. Use a spare macOS user, or **Start fresh** after a backup, if you need a clean first run. See [docs/backup.md](docs/backup.md).

## Tests

One command runs what a pull request must pass, and lists what failed at the end:

```sh
npm run check             # everything
npm run check -- web      # type-check and build (Mac and phone screens), Vitest, the bench self-test
npm run check -- rust     # format, Clippy, cargo test (needs python3), the recipe gallery
npm run check -- lint     # one check: build, mobile, tests, bench, format, lint, rust-tests, link-tests, phone-tests or gallery
```

Site:

```sh
cd site
npm run build
```

CI on Linux runs the same checks through the same script, in three jobs side by side. See [`.github/workflows/ci.yml`](.github/workflows/ci.yml). It also runs the built-in engine tests with a tiny real model, which are skipped on your machine unless you set `OUTREIN_LLAMA_SERVER` and `OUTREIN_TEST_GGUF`.

Each checkout and worktree has a build folder of its own, of several gigabytes. [docs/build-space.md](docs/build-space.md) says how it stays small.

If a test fails now and then, fix the cause. Don't add a retry or a longer wait.

### macOS CI and the `mac-ci` label

Linux CI builds the Rust code with macOS-only modules switched off by `cfg`. Those paths are checked on macOS by [`.github/workflows/macos.yml`](.github/workflows/macos.yml):

- on `main` after each merge, unless only docs or the site changed
- by hand from the Actions tab
- on a pull request that carries the **`mac-ci`** label (and on later pushes while the label stays on)

The Mac run is slower than Linux, and a pull request can be merged without waiting for it. Most don't need it at all: the run on `main` catches the rest soon after the merge. If that run fails, fix it before merging more.

Add **`mac-ci`** only when you change macOS-only code: computer use, the menu bar, the keychain, Seatbelt, Listen, or anything behind `cfg(target_os = "macos")`. Helpers used only by tests still have to compile on Linux.

## Changelog

If people will notice the change, add a small file to [`changes/`](changes/README.md), such as `changes/connect-calendar.md`, with one or more `- ` bullets. Don't edit `CHANGELOG.md`: every pull request would touch the same lines and conflict. The release script joins the files.

## Database migrations

Schema changes live in `MIGRATIONS` in [`src-tauri/src/db.rs`](src-tauri/src/db.rs). The current version is `PRAGMA user_version`, which equals the number of applied entries.

- Append a new migration. Do not edit a migration that has already shipped.
- Number it as the next `vN` in the comment (`v56` is the latest on `main` as of this writing; check the file).
- Keep older rows readable. Prefer new tables or additive columns.
- Add a test that opens an old file with `migrate_to` and checks that existing data still reads.

Settings that fit in the `settings` table as JSON often need no migration. Say so in the pull request if you skip one.

## Design system

The app uses one visual language: spacing, type, radii, color, and motion. Read [docs/design/system.md](docs/design/system.md) before changing UI. Tokens are in `src/design/tokens.ts` and `src/styles/native.css`. Shared pieces are in `src/components/design.tsx`. The screen audit is [docs/design/audit.md](docs/design/audit.md).

Match light and dark. Prefer a token when a spacing, type, radius, or width value already exists.

## Gallery recipes

A recipe is JSON and Markdown. It never carries code. To share one:

1. Make it in Outrein, or write the folder by hand.
2. Give it an id that is not a built-in id. `gallery.your-name` is a good pattern.
3. Put the folder in `gallery/your-recipe/`.
4. Set `author` in `recipe.json` to your GitHub handle.
5. Run `npm run gallery:build`.
6. Open a pull request with the folder, the packed `.outrein-recipe` file, and `index.json`.

Full notes: [gallery/README.md](gallery/README.md). You can also open a [recipe submission](https://github.com/mrlynn/outrein/issues/new?template=recipe.yml) issue if you want feedback before the pull request.

## Commit style

Recent commits on `main` use a short sentence in the imperative, with no conventional-commit prefix:

- `Add an Activity screen for long-running work`
- `Keep Auto to models on this Mac`

Say what changed. Keep the credit line a coding assistant adds to its own commits (`Co-Authored-By` or Outrein's `Assisted-by`), and don't add other `Co-authored-by` trailers. A credit line is a hint, not proof of who did the work: the development record in the pull request is. Do not commit personal chats, exports, backups, or API keys.

## Pull requests

Use the pull request template. Include tests, light and dark screenshots for UI, and a README or docs update when the change is user-facing. Keep personal content out of screenshots and fixtures.

A pull request from a fork gets an **Outside PR safety** status. If it changes anything that can run, the status waits until a maintainer has read that commit. That is normal and needs nothing from you. A new push starts it over. See [docs/outside-pull-requests.md](docs/outside-pull-requests.md).

Check what you write against the code, above all if an AI tool helped. A page that describes a command Outrein doesn't have is worse than no page.

Starter tasks, with file paths and acceptance criteria, are in [docs/community/good-first-issues.md](docs/community/good-first-issues.md).
