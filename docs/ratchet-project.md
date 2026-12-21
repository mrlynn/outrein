# Ratchet on your own project

Ratchet started out improving Outrein itself, judged by its bench. In any other project it's judged by **your project's own commands**: its tests, type check, lint and build. This page covers what works today (the charter and **Measure Now**) and what comes next.

## The charter

When you hone the goal in a project whose folder isn't an Outrein checkout, Outrein looks through the folder for commands that show the project works:

| Found | Commands it suggests | Setup |
| --- | --- | --- |
| `package.json` | `npm test` (reads the test count for Vitest and Jest), a `typecheck` or `lint` script, `npx tsc --noEmit` when there's a `tsconfig.json`, the `build` script | `npm ci`, `pnpm install`, `yarn install` or `bun install`, by lockfile |
| `pyproject.toml`, `pytest.ini`, `setup.py` | `pytest -q` (reads the count), `ruff check .` when Ruff is set up | `uv sync` or `pip install -r requirements.txt` |
| `Cargo.toml` | `cargo test` (reads the count), `cargo clippy` | |
| `go.mod` | `go test ./...`, `go vet ./...` | |
| `Makefile` with `test:` | `make test`, when nothing else was found | |

They show up as suggested answers to "How would you know it got better?" and "What must never get worse?", and the drafted charter is built from them:

- **Commands.** Each one passes when it exits 0. A **pattern** (a regular expression whose first capture is a number) also reads a number from its output, such as the test count, with **higher** or **lower** being better. Each command has a timeout (10 minutes unless you change it).
- **Primary.** The first command is the one a kept change must improve. For a pass/fail command, that means the backlog item's own check passes.
- **Gates.** Every found command is a gate: it must keep passing. You can add other commands that must pass.
- **Lanes.** `fix` and `tidy`. `tool` and `bench` work on Outrein itself, so they aren't offered here; `tune` still is, if you want Outrein's settings for your models tuned too.
- **Review.** Draft pull requests.

**Edit…** shows the commands as rows (name, command, pattern, which way is better, gate) with **Add Command** and **Find Commands**, plus the setup command. You approve every command the loop will run: nothing runs that the charter doesn't list.

## Measure Now

The **Where It Stands** card runs the charter's commands on `main` (or `master`, or the checkout's current commit when there's neither) and shows, for each one, whether it passed, the number it read, how long it took, and its output (**Why** on a failure).

It never runs in your folder. It keeps a separate git worktree in `<data>/ratchet/worktrees/<project>/base`, moves it to the commit being measured, and runs there:

- **Setup** runs the first time and again only when the setup command or a lockfile changes. `node_modules`, `.venv`, `target`, `.next/cache` and `vendor` are kept between measurements.
- Your gitignored `.env*` files are copied in, so a build that needs them works the same way.
- Commands run in your login shell (so Homebrew and nvm tools resolve), with `CI=1` and colour off, each in its own process group so a timeout ends everything it started.

The result is kept in `<data>/ratchet/measure/<project>.json`. It's the baseline every change will be measured against, and what fails there is the first thing worth fixing.

Headless:

```sh
outrein ratchet detect "My Site"    # the commands found in the project's folder
outrein ratchet measure "My Site"   # Measure Now
```

## What comes next

1. **Runs on your code.** Each cycle takes one backlog item, works on it on its own branch in its own worktree, runs setup and the same commands, and keeps the change only if every gate still passes and the primary command (or the item's check) got better. Kept changes become draft pull requests. Commands that fail at Measure Now become backlog items.
2. **Honesty rules, enforced in code.** Your existing tests are never edited or deleted (new tests are fine). CI config and the config the commands read are protected. A test count can't drop, and lint can't pass by adding disable comments.
3. **More lanes.** `tests` (add tests for untested code) and `perf` (make a measured number better, compared with the same sign test as the bench).
