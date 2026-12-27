#!/bin/bash
# Makes the worker account and the shared folder the way mini-2 has them.
set -eux
sudo sysadminctl -addUser outreinworker -fullName "Outrein Worker" -password "$(uuidgen)" -home /Users/outreinworker 2>&1 | tail -2
sudo createhomedir -c -u outreinworker >/dev/null 2>&1 || true
id outreinworker; ls -ld /Users/outreinworker
chmod 700 "$HOME"
sudo mkdir -p /Users/Shared/outrein-bootstrap; sudo chown "$(id -un)" /Users/Shared/outrein-bootstrap
cp bootstrap-mac-test/* /Users/Shared/outrein-bootstrap/; chmod 755 /Users/Shared/outrein-bootstrap /Users/Shared/outrein-bootstrap/*
# Stand-ins for Ollama and oMLX, owned by this account, and one unrelated service
mkdir -p /tmp/stand/api /tmp/stand/v1; echo '{"version":"stand-in"}' > /tmp/stand/api/version; echo '{"data":[]}' > /tmp/stand/v1/models
for p in 11434 8000 3000 55555; do (cd /tmp/stand; nohup /usr/bin/python3 -m http.server $p --bind 127.0.0.1 >/dev/null 2>&1 &); done
sleep 2
