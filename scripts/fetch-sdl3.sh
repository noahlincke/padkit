#!/usr/bin/env bash
# Gets the SDL3 that padkit builds against and ships, into vendor/.
#
# macOS: universal build with opt-in Steam Controller Bluetooth capture.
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
    stamp="$(shasum -a 256 "$0" | cut -d' ' -f1)"
    if [ -f "$out/libSDL3.dylib" ] && [ "$(cat "$out/build.sha256" 2>/dev/null || true)" = "$stamp" ]; then exit; fi
    get "SDL3-$version.tar.gz" 60311d7eb782ba4db8dcf29c01c25e04071973a464a31dd96016dcdbe3ec9427
    tar -xzf "$tmp/SDL3-$version.tar.gz" -C "$tmp"
    patch "$tmp/SDL3-$version/src/hidapi/mac/hid.c" <<'PATCH'
--- hid.c
+++ hid.c
@@ -1108,1 +1108,12 @@
-	ret = IOHIDDeviceOpen(dev->device_handle, dev->open_options);
+	if (get_vendor_id(dev->device_handle) == 0x28de && get_product_id(dev->device_handle) == 0x1303 &&
+	    SDL_GetHintBoolean("PADKIT_CAPTURE_BT", false)) {
+		dev->open_options = kIOHIDOptionsTypeSeizeDevice;
+	}
+	ret = IOHIDDeviceOpen(dev->device_handle, dev->open_options);
+	if (dev->open_options == kIOHIDOptionsTypeSeizeDevice) {
+		SDL_SetHint("PADKIT_CAPTURE_ACTIVE", ret == kIOReturnSuccess ? "1" : "0");
+	}
+	if (ret != kIOReturnSuccess && dev->open_options == kIOHIDOptionsTypeSeizeDevice) {
+		dev->open_options = kIOHIDOptionsTypeNone;
+		ret = IOHIDDeviceOpen(dev->device_handle, dev->open_options);
+	}
PATCH
    cmake -S "$tmp/SDL3-$version" -B "$tmp/build" -DCMAKE_BUILD_TYPE=Release \
      -DCMAKE_OSX_ARCHITECTURES='arm64;x86_64' -DCMAKE_OSX_DEPLOYMENT_TARGET=13.0 \
      -DSDL_SHARED=ON -DSDL_STATIC=OFF -DSDL_TEST_LIBRARY=OFF -DSDL_AUDIO=OFF -DSDL_CAMERA=OFF \
      -DSDL_GPU=OFF -DSDL_RENDER_GPU=OFF >"$tmp/log" || { tail -50 "$tmp/log"; exit 1; }
    cmake --build "$tmp/build" --parallel "$(sysctl -n hw.ncpu)" >"$tmp/log" || { tail -50 "$tmp/log"; exit 1; }
    mkdir -p "$out"
    cp -L "$tmp/build/libSDL3.dylib" "$out/libSDL3.dylib"
    # Found by its plain name, through the rpaths build.rs sets.
    install_name_tool -id @rpath/libSDL3.dylib "$out/libSDL3.dylib" 2>/dev/null
    codesign --force --sign - "$out/libSDL3.dylib" 2>/dev/null
    echo "$stamp" > "$out/build.sha256"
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
