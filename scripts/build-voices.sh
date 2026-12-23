#!/usr/bin/env bash
# Builds outrein-voices, the small program that tells speakers apart on a call,
# and puts it where Tauri's externalBin expects it
# (src-tauri/binaries/outrein-voices-<triple>).
#
#   scripts/build-voices.sh            this Mac's architecture only (dev)
#   scripts/build-voices.sh universal  arm64 + x86_64, joined with lipo (release)
#   scripts/build-voices.sh host       this machine's triple, any OS (tests)
#
# It is src-tauri/voices/main.cpp on NVIDIA's NeMo-Speech.cpp (Apache 2.0),
# with nothing to install: apart from system frameworks it is one static file.
# Apple silicon gets Metal; Intel Macs run on the CPU.
#
# Needs git, cmake (3.26+) and Xcode's command line tools. Builds go to
# $VOICES_BUILD_DIR (default target/voices) and are reused when the version,
# the program and this script have not changed.
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
mode="${1:-native}"
ours="$here/src-tauri/voices"
tag="$(sed -n 's/^tag=//p' "$ours/VERSION")"
commit="$(sed -n 's/^commit=//p' "$ours/VERSION")"
work="${VOICES_BUILD_DIR:-$here/src-tauri/target/voices}"
out="$here/src-tauri/binaries"
src="$work/src-$tag"
if command -v shasum >/dev/null; then sum() { shasum -a 256; }; else sum() { sha256sum; }; fi
stamp="$(cat "$ours"/* "$0" | sum | cut -c1-16)"
jobs="$( (sysctl -n hw.ncpu 2>/dev/null || nproc 2>/dev/null || echo 4) | head -1)"

mkdir -p "$work" "$out"
for tool in git cmake; do
  command -v "$tool" >/dev/null || { echo "error: $tool is needed (on a Mac: brew install $tool)" >&2; exit 1; }
done

# fetch <url> <tag or commit> <commit> <folder>
fetch() {
  if [ ! -d "$4/.git" ]; then
    rm -rf "$4"
    git init --quiet "$4"
    git -C "$4" remote add origin "$1"
  fi
  if [ "$(git -C "$4" rev-parse --verify --quiet HEAD || true)" != "$3" ]; then
    echo "Fetching $1 $2" >&2
    git -C "$4" fetch --quiet --depth 1 origin "$2"
    git -C "$4" checkout --quiet --force FETCH_HEAD
  fi
  [ "$(git -C "$4" rev-parse HEAD)" = "$3" ] || { echo "error: $1 $2 is not $3" >&2; exit 1; }
}
fetch https://github.com/NVIDIA/NeMo-Speech.cpp "refs/tags/$tag" "$commit" "$src"
git -C "$src" checkout --quiet --force HEAD
git -C "$src" submodule --quiet update --init --depth 1 llama.cpp
# The tokenizer library its shared sources link, at the commit NVIDIA pins.
spm_commit="$(sed -n 's/^COMMIT=//p' "$src/scripts/build_sentencepiece_static.sh")"
fetch https://github.com/google/sentencepiece "$spm_commit" "$spm_commit" "$work/sentencepiece"

# NVIDIA builds shared libraries. One static program is simpler to sign and
# can't go missing in parts. Each edit has to land, or the build stops here.
edit() { # edit <file> <from> <to>
  grep -qF "$2" "$src/$1" || { echo "error: $1 has no \"$2\"; check scripts/build-voices.sh against $tag" >&2; exit 1; }
  sed -i.orig "s/$2/$3/" "$src/$1"
}
edit src/asr/CMakeLists.txt "add_library(nemo_speech_asr SHARED" "add_library(nemo_speech_asr STATIC"
edit src/asr/CMakeLists.txt "add_library(nemo_speech_asr_c SHARED" "add_library(nemo_speech_asr_c STATIC"
echo "add_subdirectory(\"$ours\" \"\${CMAKE_BINARY_DIR}/voices\")" >> "$src/CMakeLists.txt"

# build <name> <extra cmake flags...>; prints the binary's path.
build() {
  local name="$1"; shift
  local dir="$work/build-$tag-$name"
  if [ -x "$dir/bin/outrein-voices" ] && [ "$(cat "$dir/.stamp" 2>/dev/null)" = "$stamp" ]; then
    echo "$dir/bin/outrein-voices"; return
  fi
  rm -rf "$dir"
  local flags=(-DCMAKE_BUILD_TYPE=Release -DCMAKE_POSITION_INDEPENDENT_CODE=ON)
  cmake -S "$work/sentencepiece" -B "$dir/spm" "${flags[@]}" "$@" -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
    -DSPM_BUILD_TEST=OFF -DSPM_ENABLE_SHARED=OFF -DSPM_ENABLE_TCMALLOC=OFF >&2
  cmake --build "$dir/spm" --config Release --target sentencepiece-static -j "$jobs" >&2
  mkdir -p "$dir/deps/sentencepiece/lib" "$dir/deps/sentencepiece/include"
  cp "$dir/spm/src/libsentencepiece.a" "$dir/deps/sentencepiece/lib/"
  cp "$work/sentencepiece/src/sentencepiece_processor.h" "$dir/deps/sentencepiece/include/"
  cmake -S "$src" -B "$dir" "${flags[@]}" "$@" \
    -DBUILD_SHARED_LIBS=OFF -DGGML_NATIVE=OFF -DGGML_OPENMP=OFF \
    -DNEMO_SPEECH_DEPENDENCY_PREFIX="$dir/deps" -DNEMO_SPEECH_GGML_PATCHED=OFF \
    -DNEMO_SPEECH_BUILD_DIAR=ON -DNEMO_SPEECH_BUILD_ASR=OFF -DNEMO_SPEECH_BUILD_TTS=OFF \
    -DNEMO_SPEECH_BUILD_CLI=OFF -DNEMO_SPEECH_BUILD_MIC_CAPTURE=OFF >&2
  cmake --build "$dir" --config Release --target outrein-voices -j "$jobs" >&2
  echo "$stamp" > "$dir/.stamp"
  echo "$dir/bin/outrein-voices"
}

mac_arm64() {
  build macos-arm64 -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
    -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON
}
mac_x86_64() {
  build macos-x86_64 -DCMAKE_OSX_ARCHITECTURES=x86_64 -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
    -DCMAKE_SYSTEM_PROCESSOR=x86_64 -DCMAKE_SYSTEM_NAME=Darwin \
    -DGGML_METAL=OFF -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON
}

place() { # place <binary> <triple>
  if command -v otool >/dev/null && otool -L "$1" | tail -n +2 | grep -vE '^\s*(/usr/lib/|/System/Library/)'; then
    echo "error: $1 links libraries outside the system (above)" >&2; exit 1
  fi
  install -m 755 "$1" "$out/outrein-voices-$2"
  echo "Built $out/outrein-voices-$2"
}

case "$mode" in
  universal)
    arm="$(mac_arm64)"; x86="$(mac_x86_64)"
    place "$arm" aarch64-apple-darwin
    place "$x86" x86_64-apple-darwin
    lipo -create "$arm" "$x86" -output "$out/outrein-voices-universal-apple-darwin"
    chmod 755 "$out/outrein-voices-universal-apple-darwin"
    lipo -info "$out/outrein-voices-universal-apple-darwin"
    ;;
  native)
    case "$(uname -m)" in
      arm64) place "$(mac_arm64)" aarch64-apple-darwin ;;
      x86_64) place "$(mac_x86_64)" x86_64-apple-darwin ;;
    esac
    ;;
  host)
    triple="$(rustc --print host-tuple 2>/dev/null || rustc -vV | sed -n 's/^host: //p')"
    place "$(build host)" "$triple"
    ;;
  *) echo "usage: $0 [native|universal|host]" >&2; exit 2 ;;
esac
