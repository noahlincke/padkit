#!/usr/bin/env bash
# Builds and installs padkit on the Mac, or takes it back out. Safe to rerun.
# (Not building? Download a release instead.)
#
#   install-macos.sh               build, install, start now and at login
#   install-macos.sh --no-build    install the target/release/padkit already built
#   install-macos.sh --uninstall   stop padkit and remove it; your layout stays
#
# What it changes:
#   ~/Applications/padkit.app      the program, with SDL3 inside
#   ~/.local/bin/padkit            runs the program inside the app
#   ~/.config/padkit/layout.json   only if missing
#   ~/Library/LaunchAgents/org.lincke.padkit.plist   starts it at login
#   your login keychain            a "padkit local signing" certificate, made
#                                  once. macOS ties permissions to the signature,
#                                  so signing every build the same way keeps them.
#                                  An app already there keeps its certificate.
#
# PADKIT_SIGN_IDENTITY names another certificate. PADKIT_ENTITLE=1/0 overrides
# whether to ask for the system-wide virtual pad, which macOS only allows a
# self-signed app while SIP and AMFI are off.
set -euo pipefail
trap 'echo "stopped at line $LINENO: $BASH_COMMAND" >&2' ERR

repo="$(cd "$(dirname "$0")/.." && pwd)"
app="${PADKIT_APP:-$HOME/Applications/padkit.app}"
keychain="$HOME/Library/Keychains/login.keychain-db"
wrapper="$HOME/.local/bin/padkit"
layout="${PADKIT_LAYOUT:-$HOME/.config/padkit/layout.json}"

if [ "${1:-}" = "--uninstall" ]; then
  if [ -x "$app/Contents/MacOS/padkit" ]; then "$app/Contents/MacOS/padkit" stop || true; fi
  rm -rf "$app" "$wrapper" "$HOME/Library/Application Support/padkit" "$HOME/Library/Logs/padkit.log"
  echo "padkit is removed. Your layout is still at $layout."
  echo "System Settings > Privacy & Security may still list it: remove it there too, under Input Monitoring and where you let it press keys."
  exit
fi

if [ "${1:-}" != "--no-build" ]; then
  command -v cargo >/dev/null || PATH="$HOME/.cargo/bin:$PATH"
  command -v cargo >/dev/null || { echo "cargo not found: install Rust (rustup.rs), or download a release" >&2; exit 1; }
  "$repo/scripts/fetch-sdl3.sh"
  (cd "$repo" && cargo build --release --locked -p padkit)
fi
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
"$repo/scripts/bundle-macos.sh" "$stage"
new="$stage/padkit.app"
if [ -e "$layout" ]; then
  "$new/Contents/MacOS/padkit" check --layout "$layout" || { echo "fix $layout, then run this again" >&2; exit 1; }
fi

identity="${PADKIT_SIGN_IDENTITY:-$({ codesign -dvv "$app" 2>&1 || true; } | sed -n 's/^Authority=//p' | head -1)}"
identity="${identity:-padkit local signing}"
if [ "$identity" = "padkit local signing" ] && ! security find-certificate -c "$identity" "$keychain" >/dev/null 2>&1; then
  work="$stage/cert"
  mkdir -p "$work"
  cat > "$work/cert.cnf" <<CNF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $identity
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
CNF
  # macOS's own LibreSSL: its PKCS#12 defaults are ones `security import` reads.
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
    -keyout "$work/key.pem" -out "$work/cert.pem" -config "$work/cert.cnf" >/dev/null 2>&1
  pass="padkit-$$"
  /usr/bin/openssl pkcs12 -export -inkey "$work/key.pem" -in "$work/cert.pem" -name "$identity" \
    -out "$work/id.p12" -passout "pass:$pass" >/dev/null 2>&1
  # -T lets codesign use the key without asking each time.
  security import "$work/id.p12" -k "$keychain" -P "$pass" -T /usr/bin/codesign >/dev/null
  echo "made the certificate '$identity'; if codesign asks to use it, click Always Allow"
fi

entitle="${PADKIT_ENTITLE:-}"
if [ -z "$entitle" ]; then
  entitle=0
  if csrutil status 2>/dev/null | grep -q disabled && nvram boot-args 2>/dev/null | grep -Eq 'amfi_get_out_of_my_way=(1|0x1)'; then
    entitle=1
  fi
fi
extra=()
if [ "$entitle" = 1 ]; then extra=(--entitlements "$repo/packaging/macos/virtual-pad.entitlements"); fi
codesign --force --timestamp=none --sign "$identity" "$new/Contents/Frameworks/libSDL3.dylib"
codesign --force --timestamp=none --sign "$identity" ${extra[@]+"${extra[@]}"} "$new"
codesign --verify --strict "$new"

# In place: the same path and signature keep the permissions.
launchctl bootout "gui/$(id -u)/org.lincke.padkit" 2>/dev/null || true
if [ -x "$app/Contents/MacOS/padkit" ]; then "$app/Contents/MacOS/padkit" quit >/dev/null 2>&1 || true; fi
mkdir -p "$(dirname "$app")" "$(dirname "$wrapper")"
rm -rf "$app.new"
cp -R "$new" "$app.new"
rm -rf "$app"
mv "$app.new" "$app"
# A wrapper, not a link, so that the process runs from inside padkit.app.
rm -f "$wrapper"
printf '#!/bin/sh\nexec "%s/Contents/MacOS/padkit" "$@"\n' "$app" > "$wrapper"
chmod +x "$wrapper"

[ -e "$layout" ] || "$wrapper" new-layout
"$wrapper" start
for _ in $(seq 30); do "$wrapper" ping >/dev/null 2>&1 && break; sleep 0.2; done
echo "installed $app"
echo
"$wrapper" status
echo
echo "Open $app (or run 'padkit') to see and change what your controller does."
