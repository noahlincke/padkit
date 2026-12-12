# Privacy

A controller mapper presses keys and moves the mouse, and the permissions for
that could also be used to record what you type and send it somewhere. padkit
can't send anything, and you don't have to take its word for that.

macOS 27.3 and later say so when you grant it: an app with "System & App
Protection Override" could "Read, Change, Delete, and Export All Your Data". That
is what the permission allows. This page is what stops the export.

It has no accounts, telemetry, crash reports or update checks, and no code that
uses the network. It never asks for Full Disk Access, Screen Recording, your
location, the microphone or the camera. That is a promise; the rest of this page
is what holds it to that.

## The seal

Before it opens your controller, padkit asks the system to take abilities away
from it, in a way that can't be undone until it quits. If that fails, it doesn't
run. The app that edits layouts is a separate program and seals itself the same
way.

| It can no longer | macOS | Linux | Windows |
|---|---|---|---|
| connect to, or be reached from, any network | sandbox | seccomp | Firewall rules |
| have a system service download or look up names for it | sandbox: only the services on a short list | seccomp: no new connections* | not covered |
| start another program | sandbox | seccomp | process policy |
| read your files, apart from its own and the layout | sandbox | Landlock | not covered |
| write anywhere but its own folder and log | sandbox | Landlock | not covered |

- **macOS.** While macOS is still asking you for the permissions, padkit isn't
  sealed yet, and `padkit status` says so. It seals itself once it has them.
- **\* Linux.** The agent can make no new connections of any kind. The app still
  can to programs on this computer, since drawing a window and talking to the
  agent need it, but not to the network. Landlock needs kernel 5.13 or later; the network part works on any.
- **Windows.** Only an administrator can block a program's network, so the
  installer does it with rules anyone can see under Windows Defender Firewall
  (`padkit: no network`). They don't cover connections that stay inside this
  computer. Windows gives an ordinary program no way to give up
  reading files.

The app may write to the layout's folder, since it edits the layout, and reads
the lists of installed games that Steam and the system keep. What it finds isn't
saved or passed on.

The code: [macOS](crates/padkit/src/platform/seal_macos.rs),
[Linux](crates/padkit/src/platform/seal_linux.rs),
[Windows](crates/padkit/src/platform/seal_windows.rs).

## Check it yourself

- `padkit verify` shows the system's own answers about the running agent.
- `scripts/prove-offline.sh` (`.ps1` on Windows) doesn't ask padkit anything. It
  asks the system, checks that neither the program nor SDL contains functions
  that look up names, speak HTTP or record keys, and checks every dependency
  against a reviewed list. A new one fails the build until someone reads it.
- Tests open real connections before the seal and show them refused after it. CI
  runs them on all three systems for every change.
- Any firewall or monitor of yours, such as Little Snitch or `ss -p`, should
  never see padkit.

## What this doesn't prove

- **It still presses keys.** Malicious code in padkit could type into a browser
  that does have the network. No seal prevents that; reading the source does.
- **Where your copy came from.** Downloads are built by
  [a public workflow](.github/workflows/release.yml), and
  `gh attestation verify FILE --repo OWNER/padkit` shows which commit made one,
  for releases that have an attestation. Or build it yourself.
- **The Wine pad.** [`wine/sdl2-shim.c`](wine/sdl2-shim.c) runs inside Wine,
  which has the network. padkit sends it the virtual pad's buttons, sticks and
  triggers, and nothing else.
