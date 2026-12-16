#!/usr/bin/env bash
# Reference solution: run in the workspace.
set -euo pipefail
cd inbox
mkdir -p images docs other
for f in *; do
  [ -f "$f" ] || continue
  ext="$(printf '%s' "${f##*.}" | tr '[:upper:]' '[:lower:]')"
  case "$ext" in
    jpg|jpeg|png|gif) mv -- "$f" images/ ;;
    pdf|docx|txt|md) mv -- "$f" docs/ ;;
    *) mv -- "$f" other/ ;;
  esac
done
