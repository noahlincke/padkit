#!/usr/bin/env bash
# Makes padkit.app out of a built padkit and SDL's library. The signature is
# a placeholder; install-macos.sh and the release workflow each put their own.
#
#   bundle-macos.sh OUT_DIR [BINARY]   BINARY: target/release/padkit unless given
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
app="$1/padkit.app"
bin="${2:-$repo/target/release/padkit}"
sdl="$(echo "$repo"/vendor/sdl3-macos/*/libSDL3.dylib)"
[ -f "$sdl" ] || { echo "no SDL in vendor/: run scripts/fetch-sdl3.sh" >&2; exit 1; }

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/padkit"
cp "$sdl" "$app/Contents/Frameworks/libSDL3.dylib"
cp "$repo/packaging/icons/padkit.icns" "$repo/LICENSE" "$app/Contents/Resources/"
cp "$repo/crates/padkit/assets/Inter-LICENSE.txt" "$app/Contents/Resources/"
install_name_tool -id @rpath/libSDL3.dylib "$app/Contents/Frameworks/libSDL3.dylib" 2>/dev/null
# Each half of a universal program names SDL by itself.
otool -L "$app/Contents/MacOS/padkit" | awk '/SDL3/ {print $1}' | sort -u | while read -r was; do
  install_name_tool -change "$was" @executable_path/../Frameworks/libSDL3.dylib "$app/Contents/MacOS/padkit" 2>/dev/null
done

version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$repo/Cargo.toml" | head -1)"
build="$(git -C "$repo" rev-list --count HEAD 2>/dev/null || echo 1)"
commit="$(git -C "$repo" rev-parse --short HEAD 2>/dev/null || echo unknown)"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>org.lincke.padkit</string>
  <key>CFBundleName</key><string>padkit</string>
  <key>CFBundleDisplayName</key><string>padkit</string>
  <key>CFBundleExecutable</key><string>padkit</string>
  <key>CFBundleIconFile</key><string>padkit</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$build</string>
  <key>PadkitCommit</key><string>$commit</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSUIElement</key><true/>
</dict>
</plist>
PLIST
# Changing it broke its signature, and Apple silicon runs nothing unsigned.
codesign --force --sign - "$app/Contents/Frameworks/libSDL3.dylib" 2>/dev/null
codesign --force --sign - "$app" 2>/dev/null
echo "$app ($version, $commit)"
