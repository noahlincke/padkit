# Privacy

padkit asks macOS for **Accessibility** (to press keys and move the mouse) and
**Input Monitoring** (to read the controller). Those are serious permissions:
another program with them could record what you type and send it somewhere.
padkit can't send anything, and you don't have to take its word for that.

It never asks for Full Disk Access, Screen Recording, your location, the
microphone or the camera. There are no accounts, telemetry or update checks.

## macOS: the kernel enforces it

Before it opens the controller, padkit puts itself in a macOS sandbox
([`seal.rs`](crates/padkit/src/platform/seal.rs)). It can't take it off again,
and if the sandbox can't be applied, padkit doesn't run. From then on the
kernel refuses it:

- every network connection, in or out, including to this Mac
- name lookups, and the system service that downloads on an app's behalf
- starting other programs, and opening links or apps
- reading files in your home folder, except its own, the layout, and one Steam
  status file used to warn about double input
- writing files, except its own folder and its log

While macOS is still asking you for the permissions, padkit isn't sealed yet
(`padkit status` says so). It seals itself once you have granted them.

## Check it yourself

- `padkit verify` shows the kernel's answers about the running agent.
- `scripts/prove-offline.sh` doesn't trust padkit. It asks the kernel with a
  few lines of C you can read, checks what the installed app imports, and
  checks the dependencies against a reviewed list. CI runs the last two on
  every change.
- The test `the_kernel_refuses_everything_listed` opens real connections
  before the seal, then shows them failing after it.
- `lsof -nP -i -a -c padkit` lists its internet sockets: none.

## What this doesn't prove

- **Other programs.** padkit presses keys for a living, so in principle
  malicious code in it could type into a browser. The seal can't prevent that;
  reading the source can. The same goes for other system services, where the
  seal blocks the known network ones by name rather than all of them.
- **Where your copy came from.** Build it yourself with
  `scripts/install-macos.sh`, so that the source you read is what runs.
- **The Wine pad.** `wine/sdl2-shim.c` runs inside Wine, which has the network.
  padkit sends it only the virtual pad's buttons, sticks and triggers.

## Windows

There is no seal on Windows yet. padkit's only socket there is its control
channel on 127.0.0.1, which other machines can't reach. To enforce it, block
the program in an administrator PowerShell:

```
New-NetFirewallRule -DisplayName 'padkit: no network' -Direction Outbound -Action Block `
  -Program "$env:LOCALAPPDATA\padkit\bin\padkit.exe"
```
