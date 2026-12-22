#!/bin/sh
# Writes src-tauri/llama/architectures.txt: the model architectures the pinned
# llama.cpp can load, from its src/llama-arch.cpp. The first-run scan uses it to
# say which GGUF files on this Mac the built-in engine can run.
# Run it after bumping src-tauri/llama/VERSION; a test checks the two agree.
set -eu
cd "$(dirname "$0")/.."
tag=$(sed -n 's/^tag=//p' src-tauri/llama/VERSION)
commit=$(sed -n 's/^commit=//p' src-tauri/llama/VERSION)
src=$(mktemp)
trap 'rm -f "$src"' EXIT
curl -fsSL "https://raw.githubusercontent.com/ggml-org/llama.cpp/$commit/src/llama-arch.cpp" -o "$src"
{
  echo "# Architectures llama.cpp $tag loads. Written by scripts/engine-architectures.sh."
  echo "tag=$tag"
  sed -n '/LLM_ARCH_NAMES = {/,/^};/p' "$src" |
    sed -n 's/.*LLM_ARCH_[A-Z0-9_]*, *"\([^"]*\)".*/\1/p' |
    grep -v -x -e clip -e '(unknown)'
} > src-tauri/llama/architectures.txt
wc -l src-tauri/llama/architectures.txt
