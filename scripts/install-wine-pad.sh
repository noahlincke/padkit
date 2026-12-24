#!/usr/bin/env bash
# Gives the Wine games in a Sikarugir/Wineskin wrapper padkit's virtual pad.
#
#   install-wine-pad.sh [WRAPPER.app]               build and add the shim
#   install-wine-pad.sh --uninstall [WRAPPER.app]   delete it again
#
# The default wrapper is /Applications/Steam (Windows).app. This adds one file,
# Contents/SharedSupport/wine/lib/libSDL2-2.0.0.dylib, and changes nothing
# else: Wine's library path searches wine/lib before the wrapper's Frameworks,
# and the shim passes everything on to the SDL2 there. Takes effect the next
# time the wrapper starts. Run it again if a wrapper update removes the file.
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
uninstall=0
if [ "${1:-}" = "--uninstall" ]; then uninstall=1; shift; fi
app="${1:-/Applications/Steam (Windows).app}"
real="$app/Contents/Frameworks/libSDL2-2.0.0.dylib"
dest="$app/Contents/SharedSupport/wine/lib/libSDL2-2.0.0.dylib"
id="@rpath/libpadkit-sdl2.dylib"
ours() { [ "$(otool -D "$dest" 2>/dev/null | tail -1)" = "$id" ]; }

if [ -e "$dest" ] && ! ours; then
  echo "$dest exists and is not padkit's; leaving it alone" >&2
  exit 1
fi
if [ "$uninstall" = 1 ]; then
  rm -f "$dest"
  echo "removed padkit's pad from $app"
  exit 0
fi
[ -f "$real" ] || { echo "no SDL2 at $real: is this a Sikarugir wrapper?" >&2; exit 1; }

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
out="$tmp/shim.dylib"
clang -arch x86_64 -mmacosx-version-min=11.0 -O2 -Wall -Wextra -dynamiclib -install_name "$id" \
  -Wl,-headerpad_max_install_names -Wl,-reexport_library,"$real" "$repo/wine/sdl2-shim.c" -o "$out"
install_name_tool -change "$(otool -D "$real" | tail -1)" \
  "@loader_path/../../../Frameworks/libSDL2-2.0.0.dylib" "$out" 2>/dev/null
codesign --force --sign - "$out" 2>/dev/null
# A rename, so a running Wine keeps the file it has mapped.
cp "$out" "$dest.new"
mv -f "$dest.new" "$dest"
echo "installed $dest"
echo "restart the wrapper (quit its Steam and games) to use it"
