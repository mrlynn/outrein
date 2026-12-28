#!/bin/bash
# A made-up qualification kit: three tiny tasks in the place of the real ones.  kit.sh SHARED
set -eu
q=$1/qualify; here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$q/trees" "$q/visible"
cat > "$q/briefs.json" <<'J'
{"t4": "Write the word one in made.txt.", "t5": "Write the word two in made.txt.", "t6": "Write the word three in made.txt."}
J
for n in 4 5 6; do
  d=$(mktemp -d); mkdir "$d/src"; echo "tree $n" > "$d/README.md"; (cd "$d" && tar czf "$q/trees/t$n.tar.gz" .); rm -rf "$d"; echo x > "$q/visible/t$n.rs"
done
cat > "$q/qualify_check.py" <<'P'
import shutil, sys, tempfile
from pathlib import Path
word = {"t4": "one", "t5": "two", "t6": "three"}[sys.argv[1]]
with tempfile.TemporaryDirectory(prefix="qualify-") as tmp:
    shutil.copytree(Path(sys.argv[2]).resolve(), Path(tmp) / "tree", ignore=shutil.ignore_patterns(".git"))
    made = Path(tmp) / "tree/made.txt"
    good = made.exists() and made.read_text().strip() == word
import os; print({k:v for k,v in os.environ.items() if k.startswith("CARGO")})
print("PASS" if good else "FAIL"); sys.exit(0 if good else 1)
P
cp "$here/qualify_run.py" "$here/qualify_all.py" "$here/start.sh" "$q/"
if [ -n "${PROGRAM:-}" ]; then mkdir -p "$q/program"; gzip -9nc "$PROGRAM" | split -b 20000000 - "$q/program/outrein.gz."; fi
(cd "$q" && find . -type f ! -name SHA256SUMS | sort | xargs shasum -a 256 > SHA256SUMS)
