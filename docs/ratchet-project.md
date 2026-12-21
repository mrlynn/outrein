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

## Runs on your code

Failing commands at Measure Now go straight into the backlog (source "Measure Now"): a failing lint or type check in the **tidy** lane, anything else in **fix**, each with the command itself as its check. Approve the ones it may try, then **Run Now** (or let it run on its nights).

One cycle:

1. **Goal.** A [Goal](goal.md) works on the item on its own branch `outrein/ratchet-…` cut from `main`, in its own worktree, with the charter's setup run first and your gitignored `.env*` files copied in. Its finish line is the item's check. It gets 12 turns and 60 minutes and never asks you anything.
2. **Guard.** While it works, it can't write to: your existing test files (it may add new ones), CI config (`.github/**`, `.gitlab-ci.yml`, `.circleci/**`), lockfiles, `package.json`, `pyproject.toml`, `tsconfig.json` and common test and lint configs, plus the charter's own off-limits paths.
3. **Diff check.** Rejected before measuring if it changed nothing, touched a protected path anyway, or added a line that silences a check instead of fixing it (`eslint-disable`, `@ts-ignore`, `@ts-expect-error`, `# noqa`, `# type: ignore`, `#[allow(`, `nolint`).
4. **Measure.** The charter's commands run on the change and on its base (the base measurement is reused when it's of the same commit with the same commands).
5. **Decide.** Not kept if a gate that passed now fails, or any number moved the wrong way (fewer tests is worse even when they all pass). Kept if nothing got worse and something got better: a failing command now passes, a number moved the right way, or the item's own check passes.
6. **Review.** A kept change waits on the Runs card with each command before and after. When the charter's review is draft pull requests, the branch is pushed to `origin` and a draft pull request is opened with the GitHub CLI (`gh`); without a remote or `gh`, the branch stays local and the card says why. **Merge Branch** merges it into your checkout; **Discard** removes the branch.

The tune lane still works in a project charter if you turn it on: it tunes Outrein's settings for your models, measured on the bundled bench.

## What comes next

More lanes: `tests` (add tests for untested code) and `perf` (make a measured number better, compared with the same sign test as the bench), and the worker model proposing items from the mission.
