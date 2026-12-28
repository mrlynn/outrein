#!/bin/bash
# Gets this Mac ready for the qualification tries, then opens the door to the models.
# Run it in your own account and leave it open:
#
#   bash /Users/Shared/outrein-bootstrap/qualify/start.sh
#
# The first time, it gets the new program from GitHub with your gh sign-in. It asks
# for your Mac password. It replaces a door that is already open. In the
# worker's account it puts in the new program, and closes the checkout of the later
# code, which would show the answers. To make room it removes that checkout's build
# folder and the files of earlier rounds (parts).
set -u
here=$(cd "$(dirname "$0")" && pwd)
shared=$(dirname "$here")
worker=${WORKER:-outreinworker}
program=${PROGRAM_SHA:-c65f1afc76f1d71829c4ba25b10626d824ef2e13e8eae9754a3f6657da989731}
[ "$(id -u)" != 0 ] || { echo "Run it without sudo"; exit 1; }
if [ ! -f "$here/program/outrein.gz.aa" ]; then  # built on GitHub from the commit in the plan
  command -v gh >/dev/null || { echo "NOT READY: the gh command isn't installed here"; exit 1; }
  rm -rf "$here/program"; echo "Getting the new Outrein from GitHub, 51 MB"
  gh run download "${PROGRAM_RUN:-52264808099}" -R mrlynn/outrein -n outrein-7b8235f -D "$here/program" || { echo "NOT READY: the download failed. If it says you aren't signed in, run: gh auth login"; exit 1; }
fi
(cd "$here" && shasum -a 256 -c SHA256SUMS >/dev/null) || { echo "NOT READY: the files here aren't the ones in the plan"; exit 1; }
chmod -R u+w,a+rX "$here" && chmod a+rx "$shared" "$shared"/*.py "$shared"/*.sh || exit 1
mkdir -p "$shared/results" && chmod 1733 "$shared/results" || exit 1
sudo bash -s "$worker" "$program" "$shared" <<'ROOT' || { echo "NOT READY"; exit 1; }
set -eu
home=$(eval echo "~$1")
base="$home/outrein-base"
[ -d "$base" ] || { echo "There is no $base"; exit 1; }
mkdir -p "$home/outrein-bin"
cat "$3"/qualify/program/outrein.gz.* | gunzip > "$home/outrein-bin/new"
[ "$(shasum -a 256 "$home/outrein-bin/new" | cut -d' ' -f1)" = "$2" ] || { echo "The program isn't the pinned one"; exit 1; }
mv -f "$home/outrein-bin/new" "$home/outrein-bin/outrein"
chown -R root "$home/outrein-bin"; chmod 755 "$home/outrein-bin" "$home/outrein-bin/outrein"
chown root "$base"; chmod 700 "$base"
[ -L "$base" ] || [ -L "$base/src-tauri" ] || rm -rf "$base/src-tauri/target"
bash "$3/worker-net.sh" install >/dev/null || { echo "The network block didn't load"; exit 1; }
echo "ok: the program is in place, the later code is closed, the network block is on"
ROOT
rm -rf "$shared/STOP" "$shared/PAUSE" "$shared/parts"
free=$(df -g "$HOME" | awk 'NR==2 {print $4}')
[ "$free" -ge "${NEED_GB:-12}" ] || { echo "NOT READY: $free GB free, and the tries need 12. Make room, then run this again"; exit 1; }
echo "ok: $free GB free"
pkill -U "$(id -u)" -f "$shared/model_door.py" && sleep 1
exec python3 "$shared/model_door.py" --no-omlx
