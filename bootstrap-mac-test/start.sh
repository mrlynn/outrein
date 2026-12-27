#!/bin/bash
# Gets this Mac ready for the qualification tries, then opens the door to the models.
# Run it in your own account and leave it open:
#
#   bash /Users/Shared/outrein-bootstrap/qualify/start.sh
#
# It asks for your Mac password, then for your oMLX key. It replaces a door that is
# already open. In the worker's account it puts the program in place, and closes the
# checkout of the later code, which would show the answers.
set -u
here=$(cd "$(dirname "$0")" && pwd)
shared=$(dirname "$here")
worker=${WORKER:-outreinworker}
program=${PROGRAM_SHA:-18870fadc967c66689793fb0b26e3808f4b20380ee9b8467c51140e039a4eb2b}
[ "$(id -u)" != 0 ] || { echo "Run it without sudo"; exit 1; }
(cd "$here" && shasum -a 256 -c SHA256SUMS >/dev/null) || { echo "NOT READY: the files here aren't the ones in the plan"; exit 1; }
chmod -R u+w,a+rX "$here" && chmod a+rx "$shared" "$shared"/*.py "$shared"/*.sh || exit 1
mkdir -p "$shared/results" && chmod 1733 "$shared/results" || exit 1
sudo bash -s "$worker" "$program" "$shared" <<'ROOT' || { echo "NOT READY"; exit 1; }
set -eu
home=$(eval echo "~$1")
base="$home/outrein-base"
[ -d "$base" ] || { echo "There is no $base"; exit 1; }
mkdir -p "$home/outrein-bin"
[ -f "$home/outrein-bin/outrein" ] || cp "$base/src-tauri/target/debug/outrein" "$home/outrein-bin/outrein"
chown -R root "$home/outrein-bin"; chmod 755 "$home/outrein-bin" "$home/outrein-bin/outrein"
[ "$(shasum -a 256 "$home/outrein-bin/outrein" | cut -d' ' -f1)" = "$2" ] || { echo "The program isn't the pinned one"; exit 1; }
chown root "$base"; chmod 700 "$base"
bash "$3/worker-net.sh" install >/dev/null || { echo "The network block didn't load"; exit 1; }
echo "ok: the program is in place, the later code is closed, the network block is on"
ROOT
rm -f "$shared/STOP" "$shared/PAUSE"
pkill -U "$(id -u)" -f "$shared/model_door.py" && sleep 1
exec python3 "$shared/model_door.py"
