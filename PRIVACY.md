# Privacy and system permissions

padkit reads controller input and sends keys, pointer movements and gamepad events to other apps. It needs no account and has no telemetry, crash uploads or update checks. It does not request Full Disk Access, Screen Recording, location, microphone or camera access.

The background agent reads the controller. The editor reads the installed game lists and writes the layout file. The list of detected apps stays in memory. A profile you save can contain an app name or path. Review your layout, diagnostics and logs before sharing them.

## What the operating system enforces

| Platform | Network and processes | File access |
| --- | --- | --- |
| [macOS](crates/padkit/src/platform/seal_macos.rs) | The sandbox blocks network connections and child processes. An allowlist limits access to system services. | Sandbox rules allow the files and system resources each process needs. |
| [Linux](crates/padkit/src/platform/seal_linux.rs) | Seccomp restricts sockets and process execution. The editor can use local sockets for the display and agent. | Landlock limits file access on supported kernels. |
| [Windows](crates/padkit/src/platform/seal_windows.rs) | The installer adds inbound and outbound Windows Firewall rules. A separate process policy blocks child processes. | The program retains the file access of the signed-in user. |

On macOS, the agent needs permission to post input and to read the controller. Apple gives these permissions broad capabilities. During setup the agent waits for the grants, applies its sandbox and then opens the controller. Check the [permission names for your OS](README.md#mac-permissions).

On Linux, the installer grants access to controller devices and `/dev/uinput`. Landlock requires Linux 5.13 or later. The network restrictions operate independently of Landlock.

On Windows, the firewall rules need administrator approval and apply to the installed executable paths. Moving an executable or skipping installation can leave it without a network block. The child-process policy alone cannot restrict network access. Local connections and files have separate protections.

## Verify an installation

Run `padkit status` to identify missing permissions. Run `padkit verify` to check restrictions on the running agent. On Windows, the installer checks both programs for inbound and outbound block rules across all profiles. The running agent’s verification checks its own rules, the Domain, Private and Public firewall settings and its process policy. It cannot verify every possible route through a managed network.

From a source checkout, use [the verification script](scripts/prove-offline.sh) or its [Windows equivalent](scripts/prove-offline.ps1) to inspect binary imports and the installed agent. The macOS and Linux script also checks dependencies for all target platforms. These checks cover specific APIs and policies. They cannot prove the absence of every possible data path.

For downloads with a GitHub build attestation, run `gh attestation verify FILE --repo noahlincke/padkit`. This identifies the [build workflow](.github/workflows/release.yml) and source commit.

## Limits

- **Input can affect other apps.** A program with permission to type could enter text into a browser or another networked app. Review layouts before using them.
- **The optional [Wine library](wine/sdl2-shim.c) runs inside Wine.** It receives virtual controller buttons, sticks and triggers. Wine and the game have their own network access.
- **Build and installation tools are separate.** Package managers, source setup scripts and the optional library checker can contact external services to download dependencies or game metadata.
