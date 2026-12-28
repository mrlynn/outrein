#!/bin/bash
# The account, folder and servers as mini-2 has them, with a made-up model.  setup.sh TREE.tar.gz
set -eu
here=$(cd "$(dirname "$0")" && pwd)
sudo sysadminctl -addUser outreinworker -fullName "Outrein Worker" -password "$(uuidgen)" -home /Users/outreinworker 2>&1 | tail -1
sudo createhomedir -c -u outreinworker >/dev/null 2>&1 || true
S=/Users/Shared/outrein-bootstrap; sudo mkdir -p $S ${S}-test; sudo chown "$(id -un)" $S ${S}-test; chmod 755 $S ${S}-test
cp "$here"/{worker-net.sh,reach.py,model_door.py,check_probe_stop.py} $S/; cp "$here"/{stand_in_program.py,drive.py,cargo} ${S}-test/; chmod -R a+rX ${S}-test
mkdir -p $S/pilot; cp "$here"/{pilot_run.py,pilot_check.py,brief.txt,start.sh} $S/pilot/; cp "$1" $S/pilot/tree.tar.gz
(cd $S/pilot && find . -type f ! -name SHA256SUMS | sort | xargs shasum -a 256 > SHA256SUMS)
chmod -R go= $S/*
cp ~/frozen/outrein /tmp/outrein-frozen; chmod 755 /tmp/outrein-frozen; touch /tmp/stand-in-good; echo fast > /tmp/mode; chmod 644 /tmp/mode
sudo mkdir -p /Users/outreinworker/outrein-bin /Users/outreinworker/outrein-base
sudo cp /tmp/outrein-frozen /Users/outreinworker/outrein-bin/outrein
nohup /usr/bin/python3 "$here/pretend.py" /tmp/fake.log /tmp/mode >/dev/null 2>&1 &
sleep 2; cd /tmp
export PROGRAM_SHA=$(shasum -a 256 ~/frozen/outrein | cut -d' ' -f1)
echo x >> $S/pilot/brief.txt; bash $S/pilot/start.sh </dev/null || echo "refused a changed file, as it should"
cp "$here/brief.txt" $S/pilot/; NEED_GB=99999 bash $S/pilot/start.sh </dev/null || echo "refused a full disk, as it should"
nohup env PATH=/usr/bin:/bin:/usr/sbin:/sbin PROGRAM_SHA=$PROGRAM_SHA bash $S/pilot/start.sh > /tmp/start.txt 2>&1 </dev/null &
sleep 12; cat /tmp/start.txt; ls -la $S $S/pilot
