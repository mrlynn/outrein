#!/usr/bin/env bash
# Builds llama.cpp's llama-server for the built-in engine and puts it where
# Tauri's externalBin expects it (src-tauri/binaries/llama-server-<triple>).
#
#   scripts/build-llama-server.sh            this Mac's architecture only (dev)
#   scripts/build-llama-server.sh universal  arm64 + x86_64, joined with lipo (release)
#   scripts/build-llama-server.sh host       this machine's triple, any OS (tests)
#
# The binary is static apart from system frameworks: no Homebrew dylibs, no
# OpenSSL (Outrein downloads models itself), Metal shaders embedded. Apple
# silicon gets Metal; Intel Macs run on the CPU with Accelerate.
#
# Needs git, cmake (3.14+) and Xcode's command line tools. Builds go to
# $LLAMA_BUILD_DIR (default target/llama) and are reused when the version
# and this script have not changed.
set -euo pipefail

here="$(cd "$(dirname "$0")/.." && pwd)"
mode="${1:-native}"
version_file="$here/src-tauri/llama/VERSION"
tag="$(sed -n 's/^tag=//p' "$version_file")"
commit="$(sed -n 's/^commit=//p' "$version_file")"
work="${LLAMA_BUILD_DIR:-$here/src-tauri/target/llama}"
out="$here/src-tauri/binaries"
src="$work/src-$tag"
if command -v shasum >/dev/null; then sum() { shasum -a 256; }; else sum() { sha256sum; }; fi
stamp="$(cat "$version_file" "$0" | sum | cut -c1-16)"
jobs="$( (sysctl -n hw.ncpu 2>/dev/null || nproc 2>/dev/null || echo 4) | head -1)"

mkdir -p "$work" "$out"
for tool in git cmake; do
  command -v "$tool" >/dev/null || { echo "error: $tool is needed (on a Mac: brew install $tool)" >&2; exit 1; }
done

if [ ! -d "$src/.git" ]; then
  echo "Fetching llama.cpp $tag"
  rm -rf "$src"
  git clone --quiet --depth 1 --branch "$tag" https://github.com/ggml-org/llama.cpp "$src"
fi
got="$(git -C "$src" rev-parse HEAD)"
if [ "$got" != "$commit" ]; then
  echo "error: llama.cpp $tag is $got, expected $commit (see src-tauri/llama/VERSION)" >&2
  exit 1
fi

common_flags=(
  -DCMAKE_BUILD_TYPE=Release
  -DBUILD_SHARED_LIBS=OFF
  -DGGML_NATIVE=OFF
  -DLLAMA_BUILD_TESTS=OFF
  -DLLAMA_BUILD_EXAMPLES=OFF
  -DLLAMA_BUILD_TOOLS=ON
  -DLLAMA_BUILD_SERVER=ON
  -DLLAMA_BUILD_APP=OFF
  -DLLAMA_BUILD_UI=OFF
  -DLLAMA_USE_PREBUILT_UI=OFF
  -DLLAMA_OPENSSL=OFF
  -DLLAMA_CURL=OFF
)

# build <name> <extra cmake flags...>; prints the binary's path.
build() {
  local name="$1"; shift
  local dir="$work/build-$tag-$name"
  if [ -x "$dir/bin/llama-server" ] && [ "$(cat "$dir/.stamp" 2>/dev/null)" = "$stamp" ]; then
    echo "$dir/bin/llama-server"; return
  fi
  rm -rf "$dir"
  cmake -S "$src" -B "$dir" "${common_flags[@]}" "$@" >&2
  cmake --build "$dir" --config Release --target llama-server -j "$jobs" >&2
  echo "$stamp" > "$dir/.stamp"
  echo "$dir/bin/llama-server"
}

mac_arm64() {
  build macos-arm64 -DCMAKE_OSX_ARCHITECTURES=arm64 -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
    -DGGML_METAL=ON -DGGML_METAL_EMBED_LIBRARY=ON -DGGML_BLAS=ON
}
mac_x86_64() {
  build macos-x86_64 -DCMAKE_OSX_ARCHITECTURES=x86_64 -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
    -DGGML_METAL=OFF -DGGML_BLAS=ON -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON
}

# Refuses a binary that links anything outside the system.
check_links() {
  if command -v otool >/dev/null; then
    if otool -L "$1" | tail -n +2 | grep -vE '^\s*(/usr/lib/|/System/Library/)'; then
      echo "error: $1 links libraries outside the system (above)" >&2; exit 1
    fi
  fi
}

place() { # place <binary> <triple>
  check_links "$1"
  install -m 755 "$1" "$out/llama-server-$2"
  echo "Built $out/llama-server-$2"
}

case "$mode" in
  universal)
    arm="$(mac_arm64)"; x86="$(mac_x86_64)"
    place "$arm" aarch64-apple-darwin
    place "$x86" x86_64-apple-darwin
    lipo -create "$arm" "$x86" -output "$out/llama-server-universal-apple-darwin"
    chmod 755 "$out/llama-server-universal-apple-darwin"
    lipo -info "$out/llama-server-universal-apple-darwin"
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
