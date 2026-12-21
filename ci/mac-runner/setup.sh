#!/bin/bash
# Outrein: turn a spare Mac into a free, self-hosted GitHub Actions runner.
#
# Run it on the Mac that will be the runner (an Intel Mac mini works), from an
# admin account, in Terminal:
#
#   bash setup.sh                  install, or reinstall over an old copy
#   bash setup.sh --uninstall      unregister from GitHub and remove the service
#
# Options: --repo owner/name (default mrlynn/outrein), --name runner-name
# (default this Mac's name).
#
# What it does, step by step (each step says what it is doing as it goes):
#   1. Checks macOS and the Xcode command line tools (git, clang, codesign).
#   2. Creates a hidden standard user, outrein-runner, that owns the runner and
#      runs every job. It is not an admin, so a job cannot change the system,
#      and nobody logs in as it.
#   3. Downloads the official GitHub runner and checks its SHA-256.
#   4. Installs Rust for that user with both Mac targets, so the universal
#      (Apple Silicon + Intel) app can be built on an Intel Mac, and the
#      GitHub CLI, which the release workflow uses to upload builds.
#   5. Registers the runner with the repository, labelled "outrein". The
#      one-time registration token comes straight from GitHub to this Mac:
#      through the gh CLI if it is signed in here, otherwise you copy it from
#      the GitHub page this script opens. It is never stored.
#   6. Installs a safety hook that refuses jobs from forks and from any other
#      repository, before any step of the job runs.
#   7. Installs a launchd service (a LaunchDaemon) so the runner starts at
#      boot, with nobody logged in, and restarts if it stops.
#   8. Keeps the Mac awake and turns it back on after a power cut.
#
# Then set the repository variable RUNNER to "self-hosted" to send jobs here.
# See docs/self-hosted-runner.md.

set -euo pipefail

REPO="mrlynn/outrein"
RUNNER_NAME="$(scutil --get LocalHostName 2>/dev/null || hostname -s)"
ACTION="install"
RUNNER_USER="outrein-runner"
LABEL="outrein"
DAEMON_LABEL="com.outrein.actions-runner"
DAEMON_PLIST="/Library/LaunchDaemons/${DAEMON_LABEL}.plist"
SUPPORT_DIR="/Library/Application Support/OutreinRunner"
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

while [ $# -gt 0 ]; do
  case "$1" in
    --repo) REPO="$2"; shift 2 ;;
    --name) RUNNER_NAME="$2"; shift 2 ;;
    --uninstall) ACTION="uninstall"; shift ;;
    -h|--help) sed -n '2,33p' "$0"; exit 0 ;;
    *) echo "Unknown option: $1 (try --help)"; exit 2 ;;
  esac
done

RUNNER_HOME="/Users/${RUNNER_USER}"
RUNNER_DIR="${RUNNER_HOME}/actions-runner"
SETTINGS_URL="https://github.com/${REPO}/settings/actions/runners"

say()  { printf '\n\033[1m==> %s\033[0m\n' "$*"; }
note() { printf '    %s\n' "$*"; }
die()  { printf '\n\033[31mStopped: %s\033[0m\n' "$*" >&2; exit 1; }
as_runner() { sudo -u "$RUNNER_USER" -H /bin/bash -c "cd \"$RUNNER_HOME\" && $1"; }

[ "$(uname -s)" = Darwin ] || die "this script is for macOS."
[ "$(id -u)" -ne 0 ] || die "run it as your own admin user, not with sudo. It asks for your password when it needs it."

# One-time registration or removal token, fetched from GitHub on this Mac.
# kind is "registration-token" or "remove-token".
get_token() {
  local kind="$1" token=""
  if command -v gh >/dev/null 2>&1 && gh auth status >/dev/null 2>&1; then
    token=$(gh api -X POST "repos/${REPO}/actions/runners/${kind}" --jq .token 2>/dev/null || true)
    [ -n "$token" ] && note "Got a one-time token from GitHub through gh." >&2
  fi
  if [ -z "$token" ]; then
    if [ "$kind" = registration-token ]; then
      note "Opening ${SETTINGS_URL}/new in your browser." >&2
      note "Copy the token from the line that starts with ./config.sh (the text after --token)." >&2
      open "${SETTINGS_URL}/new?arch=x64&os=osx" 2>/dev/null || true
    else
      note "Opening ${SETTINGS_URL} in your browser. Click this runner, then Remove," >&2
      note "and copy the token from the ./config.sh remove line." >&2
      open "${SETTINGS_URL}" 2>/dev/null || true
    fi
    printf '    Paste the token here (it will not show) and press Return: ' >&2
    IFS= read -rs token; echo >&2
  fi
  token="${token//[[:space:]]/}"
  [ -n "$token" ] || die "no token."
  printf '%s' "$token"
}

stop_service() {
  if sudo launchctl print "system/${DAEMON_LABEL}" >/dev/null 2>&1; then
    sudo launchctl bootout "system/${DAEMON_LABEL}" 2>/dev/null || true
    sleep 2
  fi
}

if [ "$ACTION" = uninstall ]; then
  say "Removing the Outrein runner from this Mac"
  sudo -v
  stop_service
  sudo rm -f "$DAEMON_PLIST"
  if [ -x "${RUNNER_DIR}/config.sh" ] && [ -f "${RUNNER_DIR}/.runner" ]; then
    sudo chown "$RUNNER_USER" "${RUNNER_DIR}/.env" "${RUNNER_DIR}/.path" 2>/dev/null || true
    token=$(get_token remove-token)
    as_runner "cd actions-runner && ./config.sh remove --token '${token}'" || note "GitHub did not confirm the removal; delete it at ${SETTINGS_URL} if it is still listed."
  fi
  sudo rm -rf "$SUPPORT_DIR"
  say "Done"
  note "The service is gone and the runner is unregistered."
  note "The ${RUNNER_USER} user and its files are still here. To delete them too:"
  note "  sudo sysadminctl -deleteUser ${RUNNER_USER}"
  note "Set the repository variable RUNNER back to \"github\" (or delete it) so jobs go to GitHub again."
  exit 0
fi

# 1. macOS and command line tools -------------------------------------------
say "Checking this Mac"
os_version=$(sw_vers -productVersion)
os_major=${os_version%%.*}
arch=$(uname -m)
note "macOS ${os_version} on ${arch}"
[ "$os_major" -ge 12 ] || die "macOS 12 (Monterey) or later is needed: Node 22 and current Rust and Xcode tools don't build on ${os_version}."
case "$arch" in
  x86_64) runner_arch=x64 ;;
  arm64)  runner_arch=arm64 ;;
  *) die "unknown CPU $arch" ;;
esac
if ! xcode-select -p >/dev/null 2>&1 || ! /usr/bin/xcrun --find clang >/dev/null 2>&1; then
  note "The Xcode command line tools are missing. A window will ask to install them."
  xcode-select --install 2>/dev/null || true
  die "install the command line tools from that window, then run this script again."
fi
note "Xcode command line tools: $(xcode-select -p)"
free_gb=$(df -g / | awk 'NR==2 {print $4}')
note "Free disk: ${free_gb} GB"
[ "$free_gb" -ge 20 ] || note "Warning: Rust builds of Outrein use about 10 to 15 GB. Free some space if builds fail."

note "Asking for your password once, for the steps that change the system."
sudo -v
# Keep sudo alive while the script runs.
( while kill -0 $$ 2>/dev/null; do sudo -n true; sleep 50; done ) 2>/dev/null &

# 2. The runner user ---------------------------------------------------------
say "Setting up the ${RUNNER_USER} user"
if id "$RUNNER_USER" >/dev/null 2>&1; then
  note "Already exists."
else
  # A long random password that nobody keeps: nobody logs in as this user.
  pw=$(openssl rand -base64 33 | tr -d '/+=\n')
  sudo sysadminctl -addUser "$RUNNER_USER" -fullName "Outrein CI runner" \
    -password "$pw" -home "$RUNNER_HOME" -shell /bin/bash 2>&1 | grep -v -i "secure token" || true
  unset pw
  sudo createhomedir -c -u "$RUNNER_USER" >/dev/null 2>&1 || true
  id "$RUNNER_USER" >/dev/null 2>&1 || die "could not create the ${RUNNER_USER} user."
  note "Created (standard user, not an admin)."
fi
# Keep it off the login window.
sudo dscl . create "/Users/${RUNNER_USER}" IsHidden 1
[ -d "$RUNNER_HOME" ] || die "${RUNNER_HOME} was not created."

# 3. The GitHub runner -------------------------------------------------------
say "Downloading the GitHub Actions runner"
stop_service
release_json=$(curl -fsSL https://api.github.com/repos/actions/runner/releases/latest) || die "could not reach api.github.com."
version=$(printf '%s' "$release_json" | sed -n 's/.*"tag_name": *"v\([^"]*\)".*/\1/p' | head -1)
[ -n "$version" ] || die "could not read the latest runner version."
tarball="actions-runner-osx-${runner_arch}-${version}.tar.gz"
# The release notes carry each file's checksum between these markers.
sha=$(printf '%s' "$release_json" | grep -o "BEGIN SHA osx-${runner_arch} -->[0-9a-f]\{64\}" | grep -o '[0-9a-f]\{64\}' | head -1 || true)
[ -n "$sha" ] || die "could not find the checksum for ${tarball} in the release notes."
note "Version ${version}"
# In /tmp, which the runner user can read (your own temp folder is private).
tmp=$(mktemp -d /tmp/outrein-runner.XXXXXX)
curl -fsSL -o "${tmp}/${tarball}" "https://github.com/actions/runner/releases/download/v${version}/${tarball}"
echo "${sha}  ${tmp}/${tarball}" | shasum -a 256 -c - >/dev/null || die "the download's SHA-256 does not match GitHub's. Not installing it."
note "Checksum matches."
if [ -f "${RUNNER_DIR}/.runner" ]; then
  note "A runner is already configured here: updating its files and registering it again."
  # Forget the old local registration; --replace below takes over the same name on GitHub.
  sudo rm -f "${RUNNER_DIR}/.runner" "${RUNNER_DIR}/.credentials" "${RUNNER_DIR}/.credentials_rsaparams" \
    "${RUNNER_DIR}/.env" "${RUNNER_DIR}/.path"
fi
sudo -u "$RUNNER_USER" mkdir -p "$RUNNER_DIR"
chmod 755 "$tmp"; chmod 644 "${tmp}/${tarball}"
as_runner "tar -xzf '${tmp}/${tarball}' -C actions-runner"
rm -rf "$tmp"

# 4. Rust --------------------------------------------------------------------
say "Installing Rust for ${RUNNER_USER}"
if as_runner "test -x .cargo/bin/rustup"; then
  as_runner ".cargo/bin/rustup update stable --no-self-update >/dev/null"
  note "Updated."
else
  as_runner "curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable >/dev/null"
  note "Installed."
fi
as_runner ".cargo/bin/rustup component add clippy rustfmt >/dev/null 2>&1"
as_runner ".cargo/bin/rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null"
note "$(as_runner '.cargo/bin/rustc --version') with Apple Silicon and Intel targets"

# CMake, which builds the built-in engine (llama.cpp) in CI and releases.
say "Checking for CMake"
if as_runner "PATH=\"\$HOME/bin:/usr/local/bin:/opt/homebrew/bin:\$PATH\" command -v cmake >/dev/null"; then
  note "Already available."
else
  note "Not found. Install it before the next job (for example: brew install cmake); engine builds fail without it."
fi

# GitHub CLI, which the release workflow uses to upload the build.
say "Installing the GitHub CLI for ${RUNNER_USER}"
if as_runner "PATH=\"\$HOME/bin:/usr/local/bin:/opt/homebrew/bin:\$PATH\" command -v gh >/dev/null"; then
  note "Already available."
else
  gh_json=$(curl -fsSL https://api.github.com/repos/cli/cli/releases/latest) || die "could not reach api.github.com."
  gh_version=$(printf '%s' "$gh_json" | sed -n 's/.*"tag_name": *"v\([^"]*\)".*/\1/p' | head -1)
  [ -n "$gh_version" ] || die "could not read the latest gh version."
  gh_arch=$([ "$runner_arch" = x64 ] && echo amd64 || echo arm64)
  gh_zip="gh_${gh_version}_macOS_${gh_arch}.zip"
  gh_tmp=$(mktemp -d /tmp/outrein-gh.XXXXXX)
  gh_base="https://github.com/cli/cli/releases/download/v${gh_version}"
  curl -fsSL -o "${gh_tmp}/${gh_zip}" "${gh_base}/${gh_zip}"
  curl -fsSL -o "${gh_tmp}/sums.txt" "${gh_base}/gh_${gh_version}_checksums.txt"
  (cd "$gh_tmp" && grep " ${gh_zip}\$" sums.txt | shasum -a 256 -c - >/dev/null) || die "the gh download's SHA-256 does not match. Not installing it."
  (cd "$gh_tmp" && unzip -q "$gh_zip")
  sudo -u "$RUNNER_USER" mkdir -p "${RUNNER_HOME}/bin"
  sudo install -o "$RUNNER_USER" -m 755 "${gh_tmp}/gh_${gh_version}_macOS_${gh_arch}/bin/gh" "${RUNNER_HOME}/bin/gh"
  rm -rf "$gh_tmp"
  note "Installed gh ${gh_version}."
fi

# 5. Register with GitHub ----------------------------------------------------
say "Registering the runner with ${REPO}"
token=$(get_token registration-token)
as_runner "cd actions-runner && ./config.sh --unattended --replace \
  --url 'https://github.com/${REPO}' --token '${token}' \
  --name '${RUNNER_NAME}' --labels '${LABEL}' --work _work >/dev/null" \
  || die "registration failed. The token lasts an hour and works once: get a fresh one and run the script again."
unset token
note "Registered as \"${RUNNER_NAME}\" with labels self-hosted, macOS, ${LABEL}."

# 6. Safety hook and job environment ----------------------------------------
say "Installing the safety hook"
# Root owns the hook and the runner's .env, so a job running as ${RUNNER_USER}
# cannot switch the hook off.
sudo mkdir -p "$SUPPORT_DIR"
sudo install -o root -g wheel -m 755 "${HERE}/job-started.sh" "${SUPPORT_DIR}/job-started.sh"
job_path="${RUNNER_HOME}/.cargo/bin:${RUNNER_HOME}/bin:/usr/local/bin:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin"
sudo tee "${RUNNER_DIR}/.env" >/dev/null <<ENV
LANG=en_US.UTF-8
ACTIONS_RUNNER_HOOK_JOB_STARTED=${SUPPORT_DIR}/job-started.sh
OUTREIN_REPO=${REPO}
ENV
printf '%s\n' "$job_path" | sudo tee "${RUNNER_DIR}/.path" >/dev/null
sudo chown root:wheel "${RUNNER_DIR}/.env" "${RUNNER_DIR}/.path"
sudo chmod 644 "${RUNNER_DIR}/.env" "${RUNNER_DIR}/.path"
note "Jobs from forks or other repositories will fail before their first step."

# 7. launchd service ---------------------------------------------------------
say "Installing the launchd service"
log_dir="${RUNNER_HOME}/Library/Logs"
sudo -u "$RUNNER_USER" mkdir -p "$log_dir"
sudo tee "$DAEMON_PLIST" >/dev/null <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>${DAEMON_LABEL}</string>
  <key>UserName</key><string>${RUNNER_USER}</string>
  <key>GroupName</key><string>staff</string>
  <key>ProgramArguments</key>
  <array><string>${RUNNER_DIR}/run.sh</string></array>
  <key>WorkingDirectory</key><string>${RUNNER_DIR}</string>
  <key>EnvironmentVariables</key>
  <dict>
    <key>HOME</key><string>${RUNNER_HOME}</string>
    <key>USER</key><string>${RUNNER_USER}</string>
    <key>PATH</key><string>${job_path}</string>
  </dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ThrottleInterval</key><integer>30</integer>
  <key>SessionCreate</key><true/>
  <key>ProcessType</key><string>Standard</string>
  <key>StandardOutPath</key><string>${log_dir}/outrein-runner.log</string>
  <key>StandardErrorPath</key><string>${log_dir}/outrein-runner.log</string>
</dict>
</plist>
PLIST
sudo chown root:wheel "$DAEMON_PLIST"
sudo chmod 644 "$DAEMON_PLIST"
sudo plutil -lint "$DAEMON_PLIST" >/dev/null
sudo launchctl bootstrap system "$DAEMON_PLIST"
sudo launchctl enable "system/${DAEMON_LABEL}"
sleep 8
if grep -q "state = running" <<<"$(sudo launchctl print "system/${DAEMON_LABEL}" 2>/dev/null)"; then
  note "Running. It starts at boot, with nobody logged in."
else
  note "launchd has the service but it is not running yet. Check the log:"
  note "  sudo tail -50 ${log_dir}/outrein-runner.log"
fi

# 8. Stay awake --------------------------------------------------------------
say "Keeping this Mac awake for jobs"
sudo pmset -a sleep 0 disksleep 0 autorestart 1 >/dev/null 2>&1 || note "Could not change power settings; set \"Prevent automatic sleeping\" in System Settings."
sudo systemsetup -setrestartfreeze on >/dev/null 2>&1 || true
note "System sleep off, restart after a power failure on. The display can still sleep."

say "All set"
note "Check it shows as Idle: ${SETTINGS_URL}"
note "Then send jobs here: Settings > Secrets and variables > Actions > Variables,"
note "add RUNNER = self-hosted   (https://github.com/${REPO}/settings/variables/actions/new)"
note "Log:   sudo tail -f ${log_dir}/outrein-runner.log"
note "Stop:  sudo launchctl bootout system/${DAEMON_LABEL}"
note "Start: sudo launchctl bootstrap system ${DAEMON_PLIST}"
note "Remove everything: bash $0 --uninstall"
