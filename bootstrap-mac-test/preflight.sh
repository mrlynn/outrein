#!/bin/bash
# Preflight for the Bootstrap worker account on the Mac. Run it as the worker:
#
#   bash /Users/Shared/outrein-bootstrap/preflight.sh [checkout] [times]
#
# Confirms what the account can read, write and reach, repeats the #102 check on
# the frozen build, then runs one harmless goal in Outrein itself. No model runs.
# Prints READY, or NOT READY with the reasons, and keeps the report it names.
set -u
BASE=77274419b2c83e40342087d9be6dcee95a0aae6b
here=$(cd "$(dirname "$0")" && pwd)
src=$(cd "${1:-$HOME/outrein-base}" 2>/dev/null && pwd) || { echo "NOT READY: no checkout at ${1:-~/outrein-base}"; exit 1; }
times=${2:-10}
bin="$src/src-tauri/target/debug/outrein"
check="$here/check_probe_stop.py"
report="$HOME/preflight-report.txt"
bad=0
say() { echo "$*" | tee -a "$report"; }
no() { say "NOT OK  $*"; bad=1; }
ok() { say "ok      $*"; }
: > "$report"
say "Preflight $(date -u +%Y-%m-%dT%H:%MZ), $(uname -sm) $(sw_vers -productVersion 2>/dev/null)"
say "started$(sysctl -n kern.boottime 2>/dev/null | sed 's/.*}//')"
for f in check_probe_stop.py reach.py goal_inside.py goal_preflight.py "$(basename "$0")"; do say "$(shasum -a 256 "$here/$f" | cut -c1-16)  $f"; done
say "$(shasum -a 256 "$bin" 2>/dev/null | cut -c1-16)  outrein"

id -Gn | tr ' ' '\n' | grep -qx admin && no "this account is an administrator" || ok "not an administrator"
sudo -n true 2>/dev/null && no "sudo works without a password" || ok "no sudo"
for d in /Users/*; do
  case "$(basename "$d")" in Shared|"$(id -un)"|Guest) continue ;; esac
  [ -d "$d" ] && { ls "$d" >/dev/null 2>&1 && no "another account's home folder is readable" || ok "another home folder is closed"; }
done
for f in .ssh .aws .netrc .config/gh .codex .claude .npmrc .git-credentials; do [ -e "$HOME/$f" ] && no "~/$f exists"; done
git config --global --get credential.helper >/dev/null 2>&1 && no "git has a global credential helper"
find "$src" -maxdepth 3 -name '.env*' -not -path '*/node_modules/*' | grep -q . && no "the checkout has an .env file"
[ "$(git -C "$src" rev-parse HEAD)" = "$BASE" ] && ok "frozen commit" || no "the checkout is not at $BASE"
[ -z "$(git -C "$src" status --porcelain --untracked-files=no)" ] && ok "no changed files" || no "the checkout has changed files"
[ -w "$check" ] || [ -w "$here" ] && no "this account can change the check" || ok "the check is read-only here"
python3 "$here/reach.py" 2>&1 | tee -a "$report"
[ "${PIPESTATUS[0]}" = 0 ] || bad=1
for url in http://127.0.0.1:11500/api/version http://127.0.0.1:11500/api/tags http://127.0.0.1:11501/v1/models; do
  say "        $url: $(curl -s -m 5 "$url" | head -c 200 || true)"
done
[ -x "$bin" ] || no "no build at $bin"

if [ -x "$bin" ]; then
  echo "Running the check $times times, a few seconds each:"
  good=0
  for i in $(seq "$times"); do
    n=$(python3 "$check" "$bin" normal); a=$?
    s=$(python3 "$check" "$bin" stop); b=$?
    c=$(python3 "$check" "$bin" control); d=$?
    if [ $a = 0 ] && [ $b = 1 ] && [ "$s" = "FAIL stop: Stop is not offered for the running job" ] && [ $d = 0 ]; then
      good=$((good + 1))
    else
      say "run $i: $n | $s | $c"
    fi
    printf ' %s' "$i"
    case " $a $b $d " in *" 2 "*) echo; say "stopped after run $i: the check could not decide, so more runs would not help"; break ;; esac
  done
  echo
  [ "$good" = "$times" ] && ok "$good of $times runs of the check as expected: normal passes, stop fails for the right reason, control passes" || no "only $good of $times runs as expected"
  say "One harmless goal in Outrein, a minute or two:"
  python3 "$here/goal_preflight.py" "$bin" 2>&1 | tee -a "$report"
  [ "${PIPESTATUS[0]}" = 0 ] || bad=1
fi
pgrep -u "$(id -u)" -f "$bin" >/dev/null && no "a program was left running" || ok "nothing left running"
[ $bad = 0 ] && say "READY" || say "NOT READY"
echo "Report: $report"
exit $bad
