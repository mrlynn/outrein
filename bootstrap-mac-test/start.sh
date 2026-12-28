#!/bin/bash
# Gets this Mac ready for the #102 pilot, then opens the door to the model.
# Run it in your own account and leave it open:
#
#   bash /Users/Shared/outrein-bootstrap/pilot/start.sh
#
# It asks for your Mac password. It replaces a door that is already open, checks
# that the worker has the qualified program, and turns the network block on.
set -u
here=$(cd "$(dirname "$0")" && pwd)
shared=$(dirname "$here")
worker=${WORKER:-outreinworker}
program=${PROGRAM_SHA:-c65f1afc76f1d71829c4ba25b10626d824ef2e13e8eae9754a3f6657da989731}
[ "$(id -u)" != 0 ] || { echo "Run it without sudo"; exit 1; }
(cd "$here" && shasum -a 256 -c SHA256SUMS >/dev/null) || { echo "NOT READY: the files here aren't the ones in the plan"; exit 1; }
chmod -R u+w,a+rX "$here" && chmod a+rx "$shared" "$shared"/*.py "$shared"/*.sh || exit 1
mkdir -p "$shared/results" && chmod 1733 "$shared/results" || exit 1
sudo bash -s "$worker" "$program" "$shared" <<'ROOT' || { echo "NOT READY"; exit 1; }
set -eu
home=$(eval echo "~$1")
base="$home/outrein-base"
[ -d "$base" ] || { echo "There is no $base"; exit 1; }
[ "$(shasum -a 256 "$home/outrein-bin/outrein" | cut -d' ' -f1)" = "$2" ] || { echo "The worker's program isn't the qualified one"; exit 1; }
chown root "$base"; chmod 700 "$base"
bash "$3/worker-net.sh" install >/dev/null || { echo "The network block didn't load"; exit 1; }
echo "ok: the qualified program is in place, the network block is on"
ROOT
rm -f "$shared/STOP"
free=$(df -g "$HOME" | awk 'NR==2 {print $4}')
[ "$free" -ge "${NEED_GB:-10}" ] || { echo "NOT READY: $free GB free, and the pilot needs 10. Make room, then run this again"; exit 1; }
echo "ok: $free GB free"
pkill -U "$(id -u)" -f "$shared/model_door.py" && sleep 1
exec python3 "$shared/model_door.py" --no-omlx
