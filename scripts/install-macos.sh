#!/usr/bin/env bash
# Installs padkit on the Mac, or takes it back out. Safe to rerun.
#
#   install-macos.sh               build, install, take over from padmac, start at login
#   install-macos.sh --uninstall   stop padkit and give the controller back to padmac
#   install-macos.sh --no-build    install the target/release/padkit already built
#
# What it changes:
#   ~/Applications/padkit.app      the binary with SDL3 inside, signed with a
#                                  local self-signed identity, so macOS keeps its
#                                  Accessibility and Input Monitoring grants
#                                  across rebuilds: padmac's "padmac local
#                                  signing" if it is there (codesign may already
#                                  use its key without asking), else "padkit
#                                  local signing", made once in the login keychain
#   ~/.local/bin/padkit            a wrapper that runs the binary inside the app
#   ~/.config/padkit/layout.json   only if missing: copied from the padforge.json
#                                  padmac reads, or layouts/default.json
#   LaunchAgent org.lincke.padkit  `padkit agent --log ~/Library/Logs/padkit.log` at login
#   LaunchAgent org.lincke.padmac  padkit's predecessor: if installed, stopped and
#                                  disabled (both undone by --uninstall)
#
# The virtual Xbox pad needs com.apple.developer.hid.virtual.device, which a
# self-signed app may carry only while SIP and AMFI are off; the entitlement
# is signed in only then (PADKIT_ENTITLE=1/0 overrides).
set -euo pipefail

repo="$(cd "$(dirname "$0")/.." && pwd)"
app="${PADKIT_APP:-$HOME/Applications/padkit.app}"
keychain="$HOME/Library/Keychains/login.keychain-db"
identity="${PADKIT_SIGN_IDENTITY:-}"
if [ -z "$identity" ]; then
  identity="padkit local signing"
  if ! security find-certificate -c "$identity" "$keychain" >/dev/null 2>&1 &&
    security find-certificate -c "padmac local signing" "$keychain" >/dev/null 2>&1; then
    identity="padmac local signing"
  fi
fi
label="org.lincke.padkit"
old_label="org.lincke.padmac"
domain="gui/$(id -u)"
plist="$HOME/Library/LaunchAgents/$label.plist"
log_file="$HOME/Library/Logs/padkit.log"
layout="$HOME/.config/padkit/layout.json"
wrapper="$HOME/.local/bin/padkit"

stop_agent() {
  launchctl bootout "$domain/$label" 2>/dev/null || true
  [ -x "$app/Contents/MacOS/padkit" ] && "$app/Contents/MacOS/padkit" quit >/dev/null 2>&1 || true
}

if [ "${1:-}" = "--uninstall" ]; then
  stop_agent
  rm -f "$plist"
  if [ -f "$HOME/Library/LaunchAgents/$old_label.plist" ]; then
    launchctl enable "$domain/$old_label"
    launchctl bootstrap "$domain" "$HOME/Library/LaunchAgents/$old_label.plist" 2>/dev/null || true
    echo "padkit stopped and removed from login; padmac is back."
  else
    echo "padkit stopped and removed from login. $app and $layout are still there."
  fi
  exit 0
fi

# Build.
if [ "${1:-}" != "--no-build" ]; then
  command -v cargo >/dev/null || PATH="$HOME/.cargo/bin:$PATH"
  command -v cargo >/dev/null || { echo "cargo not found: install Rust (rustup.rs)" >&2; exit 1; }
  (cd "$repo" && cargo build --release -p padkit)
fi
bin="$repo/target/release/padkit"
[ -x "$bin" ] || { echo "missing $bin" >&2; exit 1; }

# Layout: never overwrite an existing one.
if [ ! -f "$layout" ]; then
  src=""
  padmac_src="$(/usr/libexec/PlistBuddy -c 'Print :PadmacSourceLayout' "$HOME/Applications/padmac.app/Contents/Info.plist" 2>/dev/null || true)"
  for f in "${PADMAC_CONFIG:-}" "$HOME/.local/share/orion/padforge.json" "$padmac_src" "$repo/layouts/default.json"; do
    if [ -n "$f" ] && [ -f "$f" ]; then src="$f"; break; fi
  done
  mkdir -p "$(dirname "$layout")"
  cp "$src" "$layout"
  echo "layout: copied $src to $layout"
fi
"$bin" check --layout "$layout" || { echo "$layout has errors; fix them before installing" >&2; exit 1; }

# The app bundle, with SDL3 inside so a brew upgrade cannot break the signed app.
stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT
contents="$stage/padkit.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Frameworks"
cp "$bin" "$contents/MacOS/padkit"
dylib="$(otool -L "$bin" | awk '/libSDL3/ {print $1; exit}')"
[ -n "$dylib" ] || { echo "padkit is not linked against SDL3?" >&2; exit 1; }
real="$dylib"
case "$dylib" in
  @rpath/*)
    real=""
    for d in /opt/homebrew/opt/sdl3/lib /usr/local/opt/sdl3/lib ${SDL3_LIB_DIR:-}; do
      [ -f "$d/$(basename "$dylib")" ] && real="$d/$(basename "$dylib")" && break
    done ;;
esac
[ -f "$real" ] || { echo "SDL3 not found (brew install sdl3)" >&2; exit 1; }
cp -L "$real" "$contents/Frameworks/libSDL3.0.dylib"
chmod u+w "$contents/Frameworks/libSDL3.0.dylib"
install_name_tool -id "@rpath/libSDL3.0.dylib" "$contents/Frameworks/libSDL3.0.dylib" 2>/dev/null
install_name_tool -change "$dylib" "@executable_path/../Frameworks/libSDL3.0.dylib" "$contents/MacOS/padkit" 2>/dev/null

version="$(git -C "$repo" rev-parse --short HEAD 2>/dev/null || echo dev)"
cat > "$contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>$label</string>
  <key>CFBundleName</key><string>padkit</string>
  <key>CFBundleDisplayName</key><string>padkit</string>
  <key>CFBundleExecutable</key><string>padkit</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
</dict>
</plist>
EOF

entitle="${PADKIT_ENTITLE:-}"
if [ -z "$entitle" ]; then
  entitle=0
  if csrutil status 2>/dev/null | grep -q disabled &&
    nvram boot-args 2>/dev/null | grep -Eq 'amfi_get_out_of_my_way=(1|0x1)'; then
    entitle=1
  fi
fi
sign_args=()
if [ "$entitle" = 1 ]; then
  cat > "$stage/entitlements.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>com.apple.developer.hid.virtual.device</key><true/></dict></plist>
EOF
  sign_args=(--entitlements "$stage/entitlements.plist")
fi

# A self-signed certificate, made once. Signing with the same certificate
# every build keeps the designated requirement (and so the TCC grants)
# stable; an ad-hoc signature is the binary's hash and changes every build.
# The first codesign with a new key asks for the login keychain password:
# click "Always Allow" so later builds don't ask.
if ! security find-certificate -c "$identity" "$keychain" >/dev/null 2>&1; then
  work="$stage/cert"
  mkdir -p "$work"
  cat > "$work/cert.cnf" <<EOF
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
EOF
  # macOS's own LibreSSL: its PKCS#12 defaults are ones `security import` reads.
  /usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
    -keyout "$work/key.pem" -out "$work/cert.pem" -config "$work/cert.cnf" >/dev/null 2>&1
  pass="padkit-$$"
  /usr/bin/openssl pkcs12 -export -inkey "$work/key.pem" -in "$work/cert.pem" -name "$identity" \
    -out "$work/id.p12" -passout "pass:$pass" >/dev/null 2>&1
  # -T lets codesign use the key without asking each time.
  security import "$work/id.p12" -k "$keychain" -P "$pass" -T /usr/bin/codesign >/dev/null
  echo "created signing identity '$identity' in the login keychain"
fi
codesign --force --timestamp=none --sign "$identity" "$contents/Frameworks/libSDL3.0.dylib"
codesign --force --timestamp=none --sign "$identity" --identifier "$label" ${sign_args[@]+"${sign_args[@]}"} "$stage/padkit.app"
codesign --verify --strict "$stage/padkit.app"

# Install the app in place (same path, same identity: grants carry over).
stop_agent
mkdir -p "$(dirname "$app")"
rm -rf "$app.new"
cp -R "$stage/padkit.app" "$app.new"
rm -rf "$app"
mv "$app.new" "$app"

# A wrapper, not a symlink, so the process runs from inside padkit.app.
mkdir -p "$(dirname "$wrapper")"
rm -f "$wrapper"
printf '#!/bin/sh\nexec "%s/Contents/MacOS/padkit" "$@"\n' "$app" > "$wrapper"
chmod +x "$wrapper"

# padmac lets go of the controller. `disable` survives a rewrite of its plist.
if launchctl print "$domain/$old_label" >/dev/null 2>&1; then
  launchctl bootout "$domain/$old_label" 2>/dev/null || true
  echo "padmac: stopped"
fi
if [ -f "$HOME/Library/LaunchAgents/$old_label.plist" ]; then launchctl disable "$domain/$old_label"; fi

# The LaunchAgent.
mkdir -p "$(dirname "$plist")" "$(dirname "$log_file")"
xml() { sed -e 's/&/\&amp;/g' -e 's/</\&lt;/g' -e 's/>/\&gt;/g' <<<"$1"; }
cat > "$plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<!-- padkit: the controller mapper, at login. Written by scripts/install-macos.sh. -->
<plist version="1.0">
<dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key>
  <array>
    <string>$(xml "$app/Contents/MacOS/padkit")</string>
    <string>agent</string>
    <string>--log</string>
    <string>$(xml "$log_file")</string>
  </array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
  <key>ProcessType</key><string>Interactive</string>
  <key>StandardOutPath</key><string>$(xml "$log_file")</string>
  <key>StandardErrorPath</key><string>$(xml "$log_file")</string>
</dict>
</plist>
EOF
launchctl enable "$domain/$label"
launchctl bootstrap "$domain" "$plist"

for _ in $(seq 30); do sleep 0.2; "$wrapper" ping >/dev/null 2>&1 && break; done
echo "installed $app ($version)"
codesign -d -r- "$app" 2>&1 | sed -n 's/^designated => /designated requirement: /p'
if [ "$entitle" = 1 ]; then
  echo "virtual Xbox pad: entitlement signed in (SIP and AMFI are off)"
else
  echo "virtual Xbox pad: Wine games only (scripts/install-wine-pad.sh); system-wide needs SIP and AMFI off"
fi
echo
"$wrapper" status
