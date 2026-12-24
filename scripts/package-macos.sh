#!/usr/bin/env bash
# Makes the Mac download, dist/padkit-VERSION-macos.dmg: one app for Apple
# silicon and Intel. The release workflow runs this.
#
# With a Developer ID it is signed, and with an App Store Connect key also
# notarized, so macOS opens it without complaint:
#   MACOS_SIGN_IDENTITY     "Developer ID Application: NAME (TEAM)", in a keychain
#   NOTARY_KEY NOTARY_KEY_ID NOTARY_ISSUER   the .p8 file, its id, the issuer's id
# Without them the app has a placeholder signature: macOS asks people to allow
# it by hand, and to grant the permissions again after every update.
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
cd "$repo"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
export MACOSX_DEPLOYMENT_TARGET=13.0

scripts/fetch-sdl3.sh
for arch in aarch64 x86_64; do cargo build --release --locked -p padkit --bin padkit --target "$arch-apple-darwin"; done
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/dmg"
lipo -create target/{aarch64,x86_64}-apple-darwin/release/padkit -output "$stage/padkit"
scripts/bundle-macos.sh "$stage/dmg" "$stage/padkit"
app="$stage/dmg/padkit.app"
if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then
  codesign --force --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY" "$app/Contents/Frameworks/libSDL3.dylib"
  codesign --force --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY" "$app"
fi
codesign --verify --deep --strict "$app"
for f in "$app/Contents/MacOS/padkit" "$app/Contents/Frameworks/libSDL3.dylib"; do
  [ "$(lipo -archs "$f" | tr ' ' '\n' | sort | xargs)" = "arm64 x86_64" ] || { echo "$f is not universal" >&2; exit 1; }
done
"$app/Contents/MacOS/padkit" --help >/dev/null

ln -s /Applications "$stage/dmg/Applications"
mkdir -p dist
dmg="dist/padkit-$version-macos.dmg"
rm -f "$dmg"
hdiutil create -quiet -volname padkit -srcfolder "$stage/dmg" -fs HFS+ -format UDZO "$dmg"
if [ -n "${MACOS_SIGN_IDENTITY:-}" ]; then codesign --timestamp --sign "$MACOS_SIGN_IDENTITY" "$dmg"; fi
if [ -n "${NOTARY_KEY:-}" ]; then
  xcrun notarytool submit "$dmg" --key "$NOTARY_KEY" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER" --wait
  xcrun stapler staple "$dmg"
  spctl --assess --type open --context context:primary-signature -v "$dmg"
else
  echo "not notarized"
fi
echo "$dmg"
