#!/bin/bash
# Makes the worker account and the shared folder the way mini-2 has them.
set -eux
sudo sysadminctl -addUser outreinworker -fullName "Outrein Worker" -password "$(uuidgen)" -home /Users/outreinworker 2>&1 | tail -2
sudo createhomedir -c -u outreinworker >/dev/null 2>&1 || true
id outreinworker; ls -ld /Users/outreinworker
chmod 700 "$HOME"
sudo mkdir -p /Users/Shared/outrein-bootstrap; sudo chown "$(id -un)" /Users/Shared/outrein-bootstrap
cp bootstrap-mac-test/* /Users/Shared/outrein-bootstrap/; chmod 755 /Users/Shared/outrein-bootstrap /Users/Shared/outrein-bootstrap/*
# Stand-ins for Ollama and oMLX, the door in front of them, and two unrelated services
nohup /usr/bin/python3 bootstrap-mac-test/stand_in.py >/dev/null 2>&1 &
for p in 3000 55555; do nohup /usr/bin/python3 -m http.server $p --bind 127.0.0.1 --directory /tmp/ >/dev/null 2>&1 & done
sleep 2
(echo k; sleep 3000) | nohup /usr/bin/python3 /Users/Shared/outrein-bootstrap/model_door.py > /tmp/door.txt 2>&1 &
sleep 2; cat /tmp/door.txt
