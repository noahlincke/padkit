#!/usr/bin/env bash
# Makes the Linux download, dist/padkit-VERSION-linux-ARCH.tar.gz. Build it on
# the oldest system it should run on: that is the glibc it needs.
set -euo pipefail
cd "$(dirname "$0")/.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
scripts/fetch-sdl3.sh
cargo build --release --locked -p padkit --bin padkit
name="padkit-$version-linux-$(uname -m)"
rm -rf "dist/$name"
mkdir -p "dist/$name"
cp target/release/padkit vendor/sdl3-linux/*/libSDL3.so.0 packaging/linux/* packaging/padkit.svg \
  scripts/install-linux.sh LICENSE PRIVACY.md crates/padkit/assets/Inter-LICENSE.txt "dist/$name/"
"dist/$name/padkit" --help >/dev/null
tar -C dist -czf "dist/$name.tar.gz" "$name"
rm -rf "dist/${name:?}"
echo "dist/$name.tar.gz"
