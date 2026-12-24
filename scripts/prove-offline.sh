#!/usr/bin/env bash
# Checks that padkit can't reach the network, without trusting padkit to say so.
# (Windows: prove-offline.ps1.)
#
#   prove-offline.sh               the source, the installed program and the running agent
#   prove-offline.sh --build-only  the source and target/release/padkit
#   prove-offline.sh --agent PID   only a running agent
#
# 1. The dependencies are exactly the reviewed list below.
# 2. Neither the program nor its SDL3 imports a name-lookup, HTTP or
#    key-recording function.
# 3. The system's kernel says it refuses the running agent the network. On the
#    Mac this compiles a few lines of C that ask it, and on Linux it reads
#    /proc, so no padkit code is involved.
set -euo pipefail
repo="$(cd "$(dirname "$0")/.." && pwd)"
app="${PADKIT_APP:-$HOME/Applications/padkit.app}"
mac="$([ "$(uname)" = Darwin ] && echo 1 || echo 0)"
mode="${1:-}"
fail=0
ok() { echo "ok    $1"; }
bad() { echo "FAIL  $1"; fail=1; }

if [ "$mode" != "--agent" ]; then
# A new dependency fails this until someone reviews it and adds it here.
reviewed="accesskit ahash arrayvec autocfg bitflags block2 bumpalo bytemuck bytemuck_derive cfg-if color core-foundation
core-foundation-sys ecolor egui either emath epaint equivalent errno euclid fearless_simd fearless_simd_macros
foldhash font-types gethostname getrandom guillotiere harfrust hashbrown indexmap itertools itoa js-sys kurbo
libc linebender_resource_handle linux-raw-sys lock_api log memchr nohash-hasher num-traits objc2 objc2-encode
once_cell padkit padkit-core parking_lot parking_lot_core peniko pkg-config polycool proc-macro2 profiling
quote r-efi read-fonts redox_syscall rustix rustversion scopeguard sdl3-sys self_cell serde serde_core
serde_derive serde_json skrifa smallvec stable_deref_trait syn synstructure thiserror thiserror-impl
unicode-general-category unicode-ident unicode-properties unicode-segmentation uuid vcpkg vello_common
vello_cpu version_check vigem-client wasm-bindgen wasm-bindgen-macro wasm-bindgen-macro-support
wasm-bindgen-shared winapi winapi-i686-pc-windows-gnu winapi-x86_64-pc-windows-gnu windows-link windows-sys
windows-targets windows_aarch64_gnullvm windows_aarch64_msvc windows_i686_gnu windows_i686_gnullvm
windows_i686_msvc windows_x86_64_gnu windows_x86_64_gnullvm windows_x86_64_msvc x11rb x11rb-protocol yoke
yoke-derive zerocopy zerocopy-derive zerofrom zerofrom-derive zmij"
# Only build.rs uses these to describe the sources of a build. A change
# that links any of them into the mapper needs its own review.
fingerprint="block-buffer const-oid cpufeatures crypto-common digest hybrid-array sha2 typenum"
for edges in normal normal,build; do
  allowed="$reviewed"
  if [ "$edges" = normal,build ]; then allowed="$allowed $fingerprint"; fi
  crates="$(cd "$repo" && cargo tree --locked -e "$edges" --target all --prefix none | awk 'NF {print $1}' | sort -u)"
  extra="$(comm -23 <(echo "$crates") <(tr ' ' '\n' <<<"$allowed" | sort -u))"
  if [ -z "$extra" ]; then
    ok "dependencies ($edges) match the reviewed list"
  else
    bad "unreviewed dependencies ($edges): $(xargs <<<"$extra")"
  fi
done

if [ "$mode" = "--build-only" ]; then
  bins=("$repo/target/release/padkit" "$(echo "$repo"/vendor/sdl3-*/*/libSDL3.*[b0])")
elif [ "$mac" = 1 ]; then
  bins=("$app/Contents/MacOS/padkit" "$app/Contents/Frameworks/libSDL3.dylib")
else
  bins=("$HOME/.local/bin/padkit" "$HOME/.local/lib/padkit/libSDL3.so.0")
fi
# socket() and connect() stay: the control channel is a Unix socket, and only
# the kernel (step 3) can tell that apart from the internet.
banned='_?(getaddrinfo|gethostby.*|res_.*|DNSService.*|CFSocket.*|CFStream.*Host.*|CFHTTP.*|CFNetwork.*|CFURLConnection.*|nw_.*|curl_.*|CGEventTapCreate.*|OBJC_CLASS_\$_(NSURLSession|NSURLConnection|NSURLRequest|WKWebView).*)$'
for b in "${bins[@]}"; do
  [ -f "$b" ] || { bad "missing $b"; continue; }
  if [ "$mac" = 1 ]; then imports="$(nm -u "$b")"; else imports="$(nm -D --undefined-only "$b" | awk '{sub("@.*", "", $2); print $2}')"; fi
  hits="$(awk '{print $1}' <<<"$imports" | grep -E "^$banned" || true)"
  if [ -z "$hits" ]; then ok "$(basename "$b") imports nothing that looks up names, speaks HTTP or records keys"; else bad "$(basename "$b") imports $(xargs <<<"$hits")"; fi
done

fi

if [ "$mode" != "--build-only" ]; then
  # The agent the system started from the installed program.
  if [ "$mode" = "--agent" ]; then pid="$2"
  elif [ "$mac" = 1 ]; then pid="$(pgrep -f "^$app/Contents/MacOS/padkit agent" | head -1 || true)"
  else pid="$(pgrep -f "^$HOME/.local/bin/padkit agent" | head -1 || true)"; fi
  if [ -z "$pid" ]; then
    bad "no agent is running"
  elif [ "$mac" = 1 ]; then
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
  else
    # Every thread is under a filter nothing can take off. What the filter
    # refuses is tried out by the tests in seal_linux.rs.
    loose="$(grep -L '^Seccomp:[[:space:]]*2$' /proc/"$pid"/task/*/status || true)"
    if [ -z "$loose" ] && grep -q '^NoNewPrivs:[[:space:]]*1$' "/proc/$pid/status"; then ok "every thread of the agent (pid $pid) is sealed"; else bad "the agent (pid $pid) is not sealed: $loose"; fi
    sockets="$(ss -H -a -n -p -t -u -w 2>/dev/null | grep "pid=$pid," || true)"
    if [ -z "$sockets" ]; then ok "the agent has no internet socket"; else bad "the agent has internet sockets: $sockets"; fi
  fi
fi
exit $fail
