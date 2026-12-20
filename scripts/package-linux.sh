#!/usr/bin/env bash
# Makes the Linux downloads: dist/padkit-VERSION-linux-ARCH.tar.gz, and on
# Debian and Ubuntu also dist/padkit_VERSION_ARCH.deb. Build them on the oldest
# system they should run on: that is the glibc they need.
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
command -v dpkg-deb >/dev/null || exit 0

# The .deb: system-wide, so the udev rules and uinput come with it, and a
# systemd user unit that opening the app or 'padkit start' turns on.
arch="$(dpkg --print-architecture)"
deb="$(mktemp -d)"
trap 'rm -rf "$deb"' EXIT
pkg="$deb/padkit"
install -Dm755 target/release/padkit "$pkg/usr/bin/padkit"
install -Dm644 vendor/sdl3-linux/*/libSDL3.so.0 "$pkg/usr/lib/padkit/libSDL3.so.0"
install -Dm644 packaging/linux/padkit.desktop "$pkg/usr/share/applications/padkit.desktop"
install -Dm644 packaging/padkit.svg "$pkg/usr/share/icons/hicolor/scalable/apps/padkit.svg"
install -Dm644 packaging/linux/60-padkit.rules "$pkg/usr/lib/udev/rules.d/60-padkit.rules"
mkdir -p "$pkg/usr/lib/modules-load.d" "$pkg/usr/lib/systemd/user" "$pkg/usr/share/doc/padkit" "$pkg/DEBIAN"
echo uinput > "$pkg/usr/lib/modules-load.d/padkit.conf"
sed 's|^ExecStart=.*|ExecStart=/usr/bin/padkit agent|' packaging/linux/padkit.service > "$pkg/usr/lib/systemd/user/padkit.service"
cp LICENSE "$pkg/usr/share/doc/padkit/copyright"
cp PRIVACY.md crates/padkit/assets/Inter-LICENSE.txt "$pkg/usr/share/doc/padkit/"

# What the two programs need from the system, as package names.
mkdir "$deb/debian"
printf 'Source: padkit\n\nPackage: padkit\nArchitecture: any\n' > "$deb/debian/control"
depends="$(cd "$deb" && dpkg-shlibdeps -O -lpadkit/usr/lib/padkit padkit/usr/bin/padkit padkit/usr/lib/padkit/libSDL3.so.0 | sed -n 's/^shlibs:Depends=//p')"
rm -r "$deb/debian"
[ -n "$depends" ] || { echo "dpkg-shlibdeps found no dependencies" >&2; exit 1; }

cat > "$pkg/DEBIAN/control" <<CONTROL
Package: padkit
Version: $version
Architecture: $arch
Maintainer: Noah Lincke <noahlincke@users.noreply.github.com>
Depends: $depends, systemd
Section: utils
Priority: optional
Homepage: https://github.com/noahlincke/padkit
Installed-Size: $(du -sk "$pkg/usr" | cut -f1)
Description: controller mapper: keys, mouse and gamepads per app
 padkit turns game controllers into a keyboard, a mouse and virtual gamepads,
 with a profile for each app, from one layout file that people and agents can
 edit. It never uses the network.
CONTROL
cat > "$pkg/DEBIAN/postinst" <<'SCRIPT'
#!/bin/sh
set -e
if [ "$1" = configure ]; then
  modprobe uinput 2>/dev/null || true
  if command -v udevadm >/dev/null; then
    udevadm control --reload 2>/dev/null || true
    udevadm trigger --subsystem-match=misc --subsystem-match=hidraw 2>/dev/null || true
  fi
fi
SCRIPT
cat > "$pkg/DEBIAN/postrm" <<'SCRIPT'
#!/bin/sh
set -e
if [ "$1" = remove ] && command -v udevadm >/dev/null; then
  udevadm control --reload 2>/dev/null || true
fi
SCRIPT
chmod 755 "$pkg/DEBIAN/postinst" "$pkg/DEBIAN/postrm"
out="dist/padkit_${version}_$arch.deb"
dpkg-deb --root-owner-group --build "$pkg" "$out" >/dev/null
dpkg-deb --field "$out" Depends
echo "$out"
