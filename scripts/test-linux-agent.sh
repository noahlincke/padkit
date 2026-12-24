#!/usr/bin/env bash
# The whole thing on a real kernel: starts the agent, checks the seal from
# outside, plugs in a made-up controller and reads the keyboard that answers.
# Needs /dev/uinput and /dev/input open to this user; CI does that.
set -euo pipefail
cd "$(dirname "$0")/.."
export XDG_RUNTIME_DIR="${XDG_RUNTIME_DIR:-$(mktemp -d)}"
log="$(mktemp)"
cargo build --locked
cargo test --locked --no-run
target/debug/padkit agent --layout crates/padkit/tests/e2e.json >"$log" 2>&1 &
agent=$!
trap 'kill $agent 2>/dev/null || true; echo "--- the agent'"'"'s log"; cat "$log"' EXIT
for _ in $(seq 50); do target/debug/padkit ping >/dev/null 2>&1 && break; sleep 0.1; done
target/debug/padkit status
target/debug/padkit verify
scripts/prove-offline.sh --agent "$agent"
cargo test --locked -p padkit --lib -- --ignored --exact platform::linux::tests::a_controller_works_the_running_agent
target/debug/padkit quit
wait $agent
