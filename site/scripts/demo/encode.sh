#!/usr/bin/env bash
# Joins the recorded scenes into site/public/demo/outrein-demo.mp4, with half-second
# crossfades so each chapter starts on a whole multiple of SCENE_SECONDS, then an end card.
set -euo pipefail
src=${1:-/tmp/demo}
here=$(cd "$(dirname "$0")" && pwd)
out="$here/../../public/demo"
mkdir -p "$out"
node "$here/endcard.cjs" "$src/end.png"
scenes=("$src"/[0-9][0-9])
inputs=()
for d in "${scenes[@]}"; do inputs+=(-framerate 30 -i "$d/f%04d.jpg"); done
inputs+=(-loop 1 -framerate 30 -t 4 -i "$src/end.png")
n=${#scenes[@]}
filter=""
prev="[0:v]"
for ((i = 1; i <= n; i++)); do
  off=$((i * 6))
  filter+="${prev}[$i:v]xfade=transition=fade:duration=0.5:offset=${off}[v$i];"
  prev="[v$i]"
done
filter+="${prev}scale=1920:1200,format=yuv420p[out]"
ffmpeg -loglevel error -y "${inputs[@]}" -filter_complex "$filter" -map "[out]" -c:v libx264 -preset slow -crf 22 -movflags +faststart -an "$out/outrein-demo.mp4"
ffmpeg -loglevel error -y -ss 4 -i "$out/outrein-demo.mp4" -frames:v 1 -q:v 3 "$out/poster.jpg"
echo "wrote $out/outrein-demo.mp4 ($(du -h "$out/outrein-demo.mp4" | cut -f1))"
