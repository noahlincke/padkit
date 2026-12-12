#!/usr/bin/env bash
# Gets the SDL3 that padkit builds against and ships, into vendor/.
#
# macOS: SDL's own universal library, out of its release disk image.
# Linux: built here from SDL's release, since no distribution SDL runs
#        everywhere. Needs cmake, a C compiler and the packages CONTRIBUTING.md
#        lists.
# (Windows: fetch-sdl3.ps1.)
set -euo pipefail
version=3.4.22
vendor="$(cd "$(dirname "$0")/.." && pwd)/vendor"
from="https://github.com/libsdl-org/SDL/releases/download/release-$version"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

get() { # file sha256
  curl -fsSL "$from/$1" -o "$tmp/$1"
  if command -v sha256sum >/dev/null; then sum="$(sha256sum "$tmp/$1")"; else sum="$(shasum -a 256 "$tmp/$1")"; fi
  [ "${sum%% *}" = "$2" ] || { echo "$1 does not match its checksum" >&2; exit 1; }
}

case "$(uname)" in
  Darwin)
    out="$vendor/sdl3-macos/$version"
    [ -f "$out/libSDL3.dylib" ] && { echo "SDL $version already in $out"; exit; }
    get "SDL3-$version.dmg" 9f5e89a9280b25ed82fc74f647d56fc75e5aac10da3e79851db43c9725365231
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$tmp/dmg" "$tmp/SDL3-$version.dmg"
    mkdir -p "$out"
    cp -L "$tmp/dmg/SDL3.xcframework/macos-arm64_x86_64/SDL3.framework/SDL3" "$out/libSDL3.dylib" || { hdiutil detach -quiet "$tmp/dmg"; exit 1; }
    hdiutil detach -quiet "$tmp/dmg"
    # Found by its plain name, through the rpaths build.rs sets.
    install_name_tool -id @rpath/libSDL3.dylib "$out/libSDL3.dylib" 2>/dev/null
    codesign --force --sign - "$out/libSDL3.dylib" 2>/dev/null
    ;;
  Linux)
    out="$vendor/sdl3-linux/$version"
    [ -f "$out/libSDL3.so" ] && { echo "SDL $version already in $out"; exit; }
    get "SDL3-$version.tar.gz" 60311d7eb782ba4db8dcf29c01c25e04071973a464a31dd96016dcdbe3ec9427
    tar -xzf "$tmp/SDL3-$version.tar.gz" -C "$tmp"
    # No audio, camera or GPU API: padkit uses none of them.
    cmake -S "$tmp/SDL3-$version" -B "$tmp/build" -DCMAKE_BUILD_TYPE=Release -DSDL_SHARED=ON -DSDL_STATIC=OFF \
      -DSDL_TEST_LIBRARY=OFF -DSDL_AUDIO=OFF -DSDL_CAMERA=OFF -DSDL_GPU=OFF -DSDL_RENDER_GPU=OFF >"$tmp/log" || { cat "$tmp/log"; exit 1; }
    cmake --build "$tmp/build" --parallel "$(nproc)" >"$tmp/log" || { tail -50 "$tmp/log"; exit 1; }
    mkdir -p "$out"
    cp -L "$tmp/build/libSDL3.so.0" "$out/libSDL3.so.0"
    strip "$out/libSDL3.so.0"
    ln -sf libSDL3.so.0 "$out/libSDL3.so"
    ;;
esac
echo "SDL $version in $out"
