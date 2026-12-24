#!/usr/bin/env bash
# Fills in the package manager manifests for the downloads in dist/, from
# dist/SHA256SUMS: dist/padkit.rb (Homebrew) and dist/padkit.json (Scoop).
# The release workflow runs this; copy them to the tap and the bucket.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
sum() { # file
  local s
  s="$(awk -v f="$1" '$2 == f || $2 == "*" f { print $1 }' dist/SHA256SUMS)"
  [ -n "$s" ] || { echo "no checksum for $1 in dist/SHA256SUMS" >&2; exit 1; }
  echo "$s"
}
mac="$(sum "padkit-$version-macos.dmg")"
win="$(sum "padkit-$version-windows.zip")"
fill() { sed -e "s/@VERSION@/$version/g" -e "s/@MACOS_SHA256@/$mac/g" -e "s/@WINDOWS_SHA256@/$win/g" "$1"; }
fill packaging/homebrew/padkit.rb > dist/padkit.rb
fill packaging/scoop/padkit.json > dist/padkit.json
if grep -n '@[A-Z0-9_]*@' dist/padkit.rb dist/padkit.json; then echo "unfilled placeholder" >&2; exit 1; fi
echo dist/padkit.rb dist/padkit.json
