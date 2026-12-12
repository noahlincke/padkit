# padkit

A controller mapper for macOS and Windows. One layout file describes what
every button, stick, trigger and trackpad does, per app, with layers you hold
or toggle. padkit turns that into keys, mouse and scroll events, and into a
virtual Xbox pad for games that want a gamepad, Wine games on the Mac included.

It is built around the 2026 Steam Controller, trackpads and grips and all, and
reads any other controller SDL3 knows. [Add yours](CONTRIBUTING.md) if it
doesn't.

**It can't send your data anywhere.** Mappers need permissions that make
people nervous, so on macOS padkit has the kernel cut it off from the network
before it reads a single button. Check with `padkit verify`, or without
trusting padkit at all: [PRIVACY.md](PRIVACY.md).

## Design

```
controller ──SDL3──▶ input ──frame──▶ engine (kbm slot) ──outputs──▶ backend: keys, mouse, scroll, actions
                                  └─▶ engine (pad slot) ──state────▶ backend: virtual Xbox pad
                                                                        │
                       layout.json ──▶ layout ──▶ profile ◀── app in front
```

- **`crates/core`** (`padkit-core`) has no OS calls, so all of it is tested
  on any machine. It holds:
  - the layout loader (`layout.rs`), which resolves blocks, layer sets and
    platform overrides into plain rows
  - the engine (`engine.rs`): layers, activators, the trackpads
    (`tracker.rs`) and the ring
  - profile matching (`matcher.rs`) and output names (`names.rs`)
  - the virtual pad's state and its HID encoding (`xbox.rs`)
- **`crates/padkit`** is the program:
  - `input.rs` reads the controller through SDL3, the same way on both
    platforms, so grips and pads have the same names everywhere.
  - `agent.rs` ticks two engines over the same input. The kbm slot produces
    keys and mouse. The pad slot produces the virtual pad's state.
  - The agent follows the app in front, reloads the layout when it changes,
    and serves `control.rs`: a Unix socket on the Mac, loopback TCP on
    Windows.
- On the Mac, `platform/seal.rs` sandboxes the agent before it opens the
  controller. It runs no other programs, so there is nothing to let through.
- **`platform/`** is the only OS-specific code. A `Backend` posts outputs,
  drives the virtual pad, names the app in front and reports its health:

  | | Windows (`windows.rs`) | macOS (`macos.rs`) |
  |---|---|---|
  | keys, mouse, scroll | SendInput | CGEvent (media keys as system-defined events) |
  | ring placement | SetCursorPos in the client rect | pointer moved within the front app's largest window |
  | virtual pad | ViGEm Xbox 360 | IOHIDUserDevice Xbox Wireless Controller (045E:0B13) |
  | app in front | the foreground window's exe | NSWorkspace, plus a Wine process's Windows `argv[0]` |
  | on-screen keyboard | `osk.exe` | the Accessibility Keyboard shortcut |

## The layout

`~/.config/padkit/layout.json` on both platforms (`--layout` or
`$PADKIT_LAYOUT` overrides it). `padkit check` resolves it for both
platforms and lists any notes. `padkit show [PROFILE]` prints the result.

- **Rows** read `"output": "input"`, or a list of inputs, any of which fires
  the output.
  - Outputs are `Key.<name>`, `Mouse.<Left|Right|Middle|Back|Forward|X|Y|Scroll|HScroll>`,
    `Mac.<action>`, or a virtual pad target (`ButtonA`, `DPadUp`, `LeftTrigger`, ...).
  - `Key.Ctrl+Key.C` is a chord, pressed modifiers first.
  - Inputs are `A B X Y LB RB View Menu LS RS Steam QAM L4 R4 L5 R5`, the
    D-pad `DUp DDown DLeft DRight`, the triggers `LT RT`, the sticks
    `LX LY RX RY` (`-LY` and `+LY` are one direction), and the pads
    `LPadX LPadY LPadClick LPadTap` and `RPadX RPadY RPadClick RPadTap`.
- **Blocks** are named sets of rows. A row set pulls one in with
  `"use": [...]`.
- **Layers** each have `kbm` and `pad` rows. They are engaged by `hold`
  (`holdDelayMs`) or by `activators`, either hold or toggle. A toggle can
  take a `host` layer, `alsoFire` and `autoCancelMs`. With `inheritUnmapped`,
  inputs the layer doesn't use fall through to the layer below.
  `layerSets` and `layerExtras` share layers between profiles.
- **Profiles** pick themselves for the app in front. `macApps` lists bundle
  ids or `.app` paths. `games` lists Windows exe paths: whole path first,
  then file name, so games that share an exe name stay apart. On the Mac,
  a Wine process is matched by its Windows `argv[0]`. `"*"` in `macApps` is
  any Mac app that isn't a Wine game and that no other profile names. The
  `default` profile covers everything else.
- **`mac`** is a top-level section the Mac applies over the rest. Its
  `settings` and `blocks` replace rows by output name; `null` drops a row.
  Key names stay Windows-style everywhere: `Key.Win` is Command and
  `Key.Alt` is Option.
- **`settings`**:
  - pointer and scroll: `padMouseSpeed`, `padMouseAccel`, `scrollSpeed`,
    `naturalScroll`, `stickMouseSpeed`, `momentumFriction`
  - thresholds: `stickDeadzone`, `stickThreshold`, `triggerThreshold`
  - `virtualPad`, `tickHz` (250), and the layer `panel` / `panelDelayMs`
- **`touchpads`**: tap-to-click (`EnableTaps`, `TapTimeWindowMs`,
  `TapMaxMotion`) and momentum. **`keyboard`**: a short press of Steam
  (`OpenPressMs`) opens the on-screen keyboard.

### How the engine reads it

- The newest engaged layer's rows replace the base. Buttons held when the
  layer changes stay silent until released, so a held trigger doesn't turn
  into a click. Sticks carry on.
- An engaged activator's input is hidden from rows unless `holdAlsoFires`
  or `alsoFire` is set. Pressing another button during a hold delay
  engages the layer at once.
- An activator with no `host` counts only from the base layer.
- The right pad moves the pointer, with acceleration and momentum. Move
  events carry deltas, so games with a hidden cursor turn. A light, short,
  still touch is a tap. The left pad scrolls. A controller with one touchpad
  uses it as the right pad.
- A stick on `Mouse.Scroll` or `Mouse.HScroll` scrolls the way it points,
  whatever `naturalScroll` says.
- On the Mac, a held key repeats at the rate in Keyboard settings.
- When the controller disconnects, everything is let go, so powering off
  while holding a layer can't leave it stuck.

### The ring

A profile's `ring` turns a stick into click-to-move. The pointer goes on a
circle around the character, and the move input is sent.

```json
"ring": {
  "move": "L", "moveKey": "Mouse.Right", "moveRepeatMs": 110, "moveRadius": 0.16,
  "aim": "R", "aimRadius": [0.06, 0.4], "center": [0.5, 0.47], "deadzone": 0.22,
  "holdOffKeys": ["Q", "W", "E", "R", "D", "F"], "holdOffMs": 900
}
```

| Key | Meaning |
|---|---|
| `move`, `moveKey` | the stick that walks, and the input it sends |
| `moveRepeatMs` | `0`: hold the move input (PoE's Move skill). N: tap it every N ms, and again at once on a turn of more than 20° (games where a held button doesn't keep walking) |
| `moveRadius` | the circle's radius, as a fraction of the window height |
| `aim`, `aimRadius` | the stick that points without walking, nearest and farthest |
| `center` | where the character stands, as fractions of the window |
| `holdOffKeys`, `holdOffMs` | after one of these keys, no move taps for this long, or until a left click or Esc, so a move doesn't cancel the spell being aimed |

While aiming, tapped moves pause. With both sticks at rest, the trackpad
keeps the pointer. A stick that a held layer maps belongs to that layer.

## Commands

```
padkit agent [--layout FILE] [--log FILE] [--dry-run]   run the mapper
padkit check [--layout FILE]      resolve the layout for both platforms; this process's permissions
padkit show [PROFILE]             a profile's rows, layers and ring, as resolved
padkit devices                    the controllers SDL can see, with their mappings
padkit verify                     ask the macOS kernel what the agent may not do
padkit status | monitor | reload | release | quit      talk to the running agent
padkit profile [NAME|auto]        show, pin or unpin the profile
```

The agent reloads the layout within a second of a save. If the new file has
an error, it keeps running the last good one.

## Install

### macOS

```
brew install sdl3
scripts/install-macos.sh               # build, install, start at login
scripts/install-macos.sh --uninstall   # stop and remove the LaunchAgent
```

The script does the following:

- Builds `~/Applications/padkit.app` (bundle id `org.lincke.padkit`) with
  SDL3 inside, and writes a `~/.local/bin/padkit` wrapper.
- Creates `~/.config/padkit/layout.json` from `layouts/default.json` if it is
  missing. In Mac apps the controller then runs the Mac; Wine games get an
  Xbox pad.
- Installs the `org.lincke.padkit` LaunchAgent, logging to
  `~/Library/Logs/padkit.log`.
- If padmac (padkit's predecessor) is installed, disables its LaunchAgent.
  `--uninstall` turns it back on.

**Signing.** macOS ties privacy grants to the app's designated requirement.
The app is signed with a local self-signed certificate. It reuses "padmac
local signing" if present, else makes "padkit local signing" once in the
login keychain. With the same certificate every build, the grants survive
rebuilds. The first signing with a new certificate asks for the login
keychain password. Click **Always Allow**. The certificate is trusted for
nothing, so `security find-identity` shows `CSSMERR_TP_NOT_TRUSTED`; that's
expected.

**Permissions.** On first start the agent asks for one grant, then the next:

1. **Accessibility**, which keys and mouse need. Open System Settings →
   Privacy & Security → Accessibility and turn **padkit** on.
2. **Input Monitoring**, which reading the controller needs. Open System
   Settings → Privacy & Security → Input Monitoring and turn **padkit** on.
   The agent then restarts itself so it can open the controller.

Then it seals itself. It never needs Full Disk Access or Screen Recording.

`padkit status` lists anything still missing. Once both are on, it shows
`input: N reports/s`.

**Virtual pad.** Creating an IOHIDUserDevice needs the restricted
`com.apple.developer.hid.virtual.device` entitlement. A self-signed app can
carry it only while SIP and AMFI are off. The script signs the entitlement
in only then; `PADKIT_ENTITLE=1` or `0` overrides it. Without it, padkit
runs everything except the pad, and `padkit status` says why.

**Virtual pad for Wine games, with SIP on.** Games in a Sikarugir/Wineskin
wrapper can get the pad without that entitlement:

```
scripts/install-wine-pad.sh ["/Applications/Steam (Windows).app"]
scripts/install-wine-pad.sh --uninstall [WRAPPER.app]
```

This adds one file to the wrapper, `wine/lib/libSDL2-2.0.0.dylib`, built from
`wine/sdl2-shim.c`. Wine loads it in place of the wrapper's SDL2, and it passes
everything on to that one. It also adds a virtual Xbox pad fed by padkit over
`~/Library/Application Support/padkit/wine-pad.sock`
(`platform/wine_pad.rs`). It hides the real Steam Controller and macOS Steam's
virtual pad (045E:028E, so a real Xbox 360 pad too) from Wine. Restart the
wrapper after installing, and install again if a wrapper update removes the
file. padkit serves this pad only while the IOHIDUserDevice one is unavailable.
The pad stays attached, at rest, when padkit stops.

**Steam.** If macOS Steam has the controller under Steam Input, every input
happens twice. Quit Steam, or turn Steam Input off for this controller.
`padkit status` warns about it.

### Windows

```
scripts\fetch-sdl3.ps1                    # SDL3 3.4.22 (checksummed) into vendor\
scripts\install-windows.ps1               # build, install, start at logon
scripts\install-windows.ps1 -Uninstall    # stop and hand the controller back to PadForge
```

The virtual pad needs ViGEmBus. If HidHide hides the controller, the script
registers padkit with it. It builds with the `x86_64-pc-windows-gnu`
toolchain, so Visual Studio isn't needed.

## Development

See [CONTRIBUTING.md](CONTRIBUTING.md). `cargo test` runs the core's tests against
`crates/core/tests/fixtures/layout.json`. They cover the engine, the
layout, the ring, the pad slot and the Xbox report bytes. Platform code
stays in `platform/` behind `cfg`, and anything that can be decided
without the OS belongs in core.

## Release notes

- **0.1**
  - Both platforms.
  - The macOS backend replaces padmac: CGEvent output, the IOHIDUserDevice
    pad, Wine `argv[0]` matching, and permission checks in
    `status` and `check`.
  - Known gap: on the Mac, the layer panel (`settings.panel`) isn't shown
    yet.

## License

[Apache-2.0](LICENSE). padkit contains no PadForge code (PadForge is
CC BY-NC-SA 4.0). SDL3 (zlib) is fetched at build time, not vendored.
