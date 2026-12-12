#!/usr/bin/env bash
# Installs padkit on Linux for this user, or takes it back out. Safe to rerun.
#
#   install-linux.sh               build (or use the release next to this), install, start
#   install-linux.sh --uninstall   stop padkit and remove it; your layout stays
#
# What it changes:
#   ~/.local/bin/padkit, ~/.local/lib/padkit/       the program and its SDL3
#   ~/.local/share/applications/padkit.desktop      the app in your menu
#   ~/.config/systemd/user/padkit.service           starts the agent when you log in
#   ~/.config/padkit/layout.json                    only if missing
#   /etc/udev/rules.d/60-padkit.rules               lets you use your controller and
#   /etc/modules-load.d/padkit.conf                 /dev/uinput; these two ask for sudo
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
if [ -x "$here/padkit" ]; then release=1 root="$here"; else release=0 root="$(cd "$here/.." && pwd)"; fi
bin="$HOME/.local/bin" lib="$HOME/.local/lib/padkit" share="$HOME/.local/share"
unit="$HOME/.config/systemd/user/padkit.service"
layout="$HOME/.config/padkit/layout.json"
rules=/etc/udev/rules.d/60-padkit.rules modules=/etc/modules-load.d/padkit.conf
systemd() { command -v systemctl >/dev/null && systemctl --user "$@"; }
admin() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo "$@"; fi; }

if [ "${1:-}" = "--uninstall" ]; then
  [ -x "$bin/padkit" ] && "$bin/padkit" quit >/dev/null 2>&1 || true
  systemd disable --now padkit.service 2>/dev/null || true
  rm -rf "$lib" "$bin/padkit" "$unit" "$share/applications/padkit.desktop" "$share/icons/hicolor/scalable/apps/padkit.svg"
  if [ -f "$rules" ]; then admin rm -f "$rules" "$modules"; fi
  echo "padkit is removed. Your layout is still at $layout."
  exit
fi

if [ "$release" = 1 ]; then
  built="$root/padkit" sdl="$root/libSDL3.so.0" files="$root"
else
  if [ "${1:-}" != "--no-build" ]; then
    "$root/scripts/fetch-sdl3.sh"
    (cd "$root" && cargo build --release --locked -p padkit)
  fi
  built="$root/target/release/padkit" files="$root/packaging/linux"
  sdl="$(echo "$root"/vendor/sdl3-linux/*/libSDL3.so.0)"
fi

mkdir -p "$bin" "$lib" "$(dirname "$unit")" "$(dirname "$layout")" "$share/applications" "$share/icons/hicolor/scalable/apps"
# A rename, so a running padkit keeps the file it has open.
put() { cp "$1" "$2.new" && chmod "$3" "$2.new" && mv -f "$2.new" "$2"; }
put "$sdl" "$lib/libSDL3.so.0" 644
put "$built" "$bin/padkit" 755
put "$files/padkit.desktop" "$share/applications/padkit.desktop" 644
sed -i "s|^Exec=padkit|Exec=$bin/padkit|" "$share/applications/padkit.desktop"
if [ -f "$files/padkit.svg" ]; then icon="$files/padkit.svg"; else icon="$root/packaging/padkit.svg"; fi
put "$icon" "$share/icons/hicolor/scalable/apps/padkit.svg" 644
put "$files/padkit.service" "$unit" 644
if [ ! -e "$layout" ]; then
  "$bin/padkit" new-layout
fi
"$bin/padkit" check || { echo "fix the layout, then run this again" >&2; exit 1; }

if ! cmp -s "$files/60-padkit.rules" "$rules"; then
  echo "Letting you use your controller and /dev/uinput (this needs sudo):"
  admin install -Dm644 "$files/60-padkit.rules" "$rules"
  echo uinput | admin tee "$modules" >/dev/null
  admin modprobe uinput || true
  if command -v udevadm >/dev/null; then
    admin udevadm control --reload
    admin udevadm trigger --subsystem-match=misc --subsystem-match=hidraw
  fi
fi

case ":$PATH:" in *":$bin:"*) ;; *) echo "note: $bin is not on your PATH" ;; esac
if systemd daemon-reload 2>/dev/null; then
  systemd enable padkit.service
  systemd restart padkit.service
  for _ in $(seq 20); do "$bin/padkit" ping >/dev/null 2>&1 && break; sleep 0.2; done
  "$bin/padkit" status
else
  echo "No systemd user session here: have your desktop run '$bin/padkit agent' at login."
fi
