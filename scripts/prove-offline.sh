#!/usr/bin/env bash
# Checks that padkit can't reach the network, without trusting padkit to say so.
#
#   prove-offline.sh               the source, the installed app and the running agent
#   prove-offline.sh --build-only  the source and target/release/padkit (what CI runs)
#
# 1. The dependencies are exactly the reviewed list below.
# 2. Neither the program nor its SDL3 imports a name-lookup, HTTP or
#    key-recording function.
# 3. The macOS kernel says it refuses the running agent the network. This
#    compiles a few lines of C that ask it, so no padkit code is involved.
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
app="${PADKIT_APP:-$HOME/Applications/padkit.app}"
fail=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; fail=1; }

# A new dependency fails this until someone reviews it and adds it here.
reviewed="block2 core-foundation core-foundation-sys equivalent foldhash hashbrown indexmap itoa libc memchr
objc2 objc2-encode padkit padkit-core pkg-config proc-macro2 quote sdl3-sys serde serde_core serde_derive serde_json syn
unicode-ident vcpkg vigem-client winapi winapi-i686-pc-windows-gnu winapi-x86_64-pc-windows-gnu windows-sys
windows-targets windows_aarch64_gnullvm windows_aarch64_msvc windows_i686_gnu windows_i686_gnullvm
windows_i686_msvc windows_x86_64_gnu windows_x86_64_gnullvm windows_x86_64_msvc zmij"
crates="$(cd "$repo" && cargo tree --locked -e normal,build --target all --prefix none | awk 'NF {print $1}' | sort -u)"
extra="$(comm -23 <(echo "$crates") <(tr ' ' '\n' <<<"$reviewed" | sort -u))"
if [ -z "$extra" ]; then ok "every dependency is on the reviewed list"; else bad "unreviewed dependencies: $(xargs <<<"$extra")"; fi

if [ "${1:-}" = "--build-only" ]; then
  bins=("$repo/target/release/padkit")
else
  bins=("$app/Contents/MacOS/padkit" "$app/Contents/Frameworks/libSDL3.0.dylib")
fi
# socket() and connect() stay: the control channel is a Unix socket, and only
# the kernel (step 3) can tell that apart from the internet.
banned='_(getaddrinfo|gethostby.*|res_.*|DNSService.*|CFSocket.*|CFStream.*Host.*|CFHTTP.*|CFNetwork.*|CFURLConnection.*|nw_.*|curl_.*|CGEventTapCreate.*|OBJC_CLASS_\$_(NSURLSession|NSURLConnection|NSURLRequest|WKWebView).*)$'
for b in "${bins[@]}"; do
  [ -f "$b" ] || { bad "missing $b"; continue; }
  imports="$(nm -u "$b")"
  hits="$(awk '{print $1}' <<<"$imports" | grep -E "^$banned" || true)"
  if [ -z "$hits" ]; then ok "$(basename "$b") imports nothing that looks up names, speaks HTTP or records keys"; else bad "$(basename "$b") imports $(xargs <<<"$hits")"; fi
done

if [ "${1:-}" != "--build-only" ]; then
  # The agent launchd runs from the installed app.
  pid="$(pgrep -f "^$app/Contents/MacOS/padkit agent" | head -1 || true)"
  if [ -z "$pid" ]; then
    bad "no agent is running from $app"
  else
    tmp="$(mktemp -d)"
    trap 'rm -rf "$tmp"' EXIT
    cat > "$tmp/ask.c" <<'C'
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
int sandbox_check(pid_t, const char *, int, ...);
int main(int argc, char **argv) {
    (void)argc;
    const char *ops[] = {"network-outbound", "network-inbound", "process-fork"};
    int allowed = 0;
    for (int i = 0; i < 3; i++) {
        int no = sandbox_check(atoi(argv[1]), ops[i], 0) == 1;
        printf("      %s: %s\n", ops[i], no ? "refused" : "ALLOWED");
        allowed |= !no;
    }
    // This unsealed process, to show the question can be answered "allowed".
    if (sandbox_check(getpid(), ops[0], 0) == 1) puts("      (this shell is sandboxed too, so the answer proves less)");
    return allowed;
}
C
    cc -o "$tmp/ask" "$tmp/ask.c"
    if "$tmp/ask" "$pid"; then ok "the kernel refuses the agent (pid $pid) the network"; else bad "the kernel does not refuse the agent (pid $pid) everything above"; fi
  fi
fi
exit $fail
