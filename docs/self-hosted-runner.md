# Running CI on our own Mac

GitHub Actions bills by the minute on private repositories, and macOS minutes cost about ten times Linux minutes. Two things make CI free:

1. **A public repository.** GitHub-hosted runners, macOS included, cost nothing on public repositories.
2. **A self-hosted runner.** Jobs that run on a Mac we own cost nothing, public or private.

Whichever you use, set the Actions budget to $0 in [Billing](https://github.com/settings/billing). Then jobs stop instead of costing money if something is misconfigured.

The workflows pick a runner from one repository variable, `RUNNER`:

| `RUNNER` | Where jobs run |
| --- | --- |
| unset or `github` | GitHub's runners: `ubuntu-latest` for `ci.yml`, `macos-latest` for `macos.yml` |
| `self-hosted` | The Mac labelled `outrein` (all jobs in `ci.yml` and `macos.yml`) |

Set it at **Settings › Secrets and variables › Actions › Variables**. Flip it back to `github` at any time; nothing else changes. With `self-hosted`, jobs queue while the Mac is off, so switch back if it will be away for long.

The Linux-only step in `ci.yml` (installing the Tauri system libraries with apt) is skipped on the Mac, and the Rust checks there also cover the macOS-only modules. Timeouts are longer on the Mac, since an older Mac mini builds Rust more slowly than GitHub's machines.

## Safety on a public repository

A self-hosted runner runs whatever code a job checks out, so it must only run our own code. Three layers keep it that way:

1. **The workflows** send a pull request to the Mac only when its branch is in this repository. Pull requests from forks always go to GitHub's runners, which are free on a public repository.
2. **A hook on the Mac** (`ci/mac-runner/job-started.sh`) runs before every job and fails it unless it comes from this repository and is a push, a schedule, a manual run or a pull request from a branch in this repository. A fork can edit a workflow in its pull request, but it cannot edit this hook: it lives on the Mac, owned by root.
3. **A separate, non-admin macOS user** (`outrein-runner`) runs every job, so a job cannot change the system or read your own files.

Also, in **Settings › Actions › General › Fork pull request workflows from outside collaborators**, choose **Require approval for all outside collaborators**.

## Setting up the Mac

The Mac needs macOS 12 or later, about 20 GB free, and a wired or reliable network connection. An Intel Mac can build the universal (Apple Silicon and Intel) app: the script installs Rust with both targets.

On the Mac, signed in as an admin user:

1. Install the Xcode command line tools: `xcode-select --install`.
2. Get `ci/mac-runner/setup.sh` and `ci/mac-runner/job-started.sh` into one folder on the Mac (clone the repository, or AirDrop the two files).
3. In Terminal, in that folder: `bash setup.sh`
4. When it asks, enter your password, then paste the registration token. If the [GitHub CLI](https://cli.github.com) is installed and signed in on the Mac, the script fetches the token itself. Otherwise it opens the repository's **New self-hosted runner** page: copy the value after `--token` in the `./config.sh` line. The token works once and expires after an hour, and it goes from GitHub to the Mac without passing through anyone else.
5. Check the runner shows as **Idle** at **Settings › Actions › Runners**.
6. Set the `RUNNER` variable to `self-hosted`.

The script installs the runner as a launchd service (`/Library/LaunchDaemons/com.outrein.actions-runner.plist`), so it starts at boot with nobody logged in and restarts if it stops. It also turns off system sleep and turns on restart after a power failure.

Run the script again to update or repair the runner. `bash setup.sh --uninstall` unregisters it and removes the service.

### Day to day

| What | Command |
| --- | --- |
| Watch the log | `sudo tail -f /Users/outrein-runner/Library/Logs/outrein-runner.log` |
| Stop the runner | `sudo launchctl bootout system/com.outrein.actions-runner` |
| Start it again | `sudo launchctl bootstrap system /Library/LaunchDaemons/com.outrein.actions-runner.plist` |
| Free disk space | `sudo rm -rf /Users/outrein-runner/actions-runner/_work/outrein/outrein/src-tauri/target` |

The runner updates itself when GitHub releases a new version.
