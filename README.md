# padkit

The Steam Controller on macOS and Windows from one layout file. It replaces
three earlier pieces: PadForge plus `padforge.ps1` on Windows, padmac on the
Mac, and the `padring` helper.

- **One layout** (`~/.config/padkit/layout.json`), the same file on every machine.
  Blocks, `use`, layer sets, `$menus`, `layerExtras` and the `mac` override
  section work as they did in padforge.json, so the old file loads as it is.
- **One engine** (`crates/core`, no OS calls): layers, hold/toggle activators,
  the trackpads (taps, momentum), per-app profiles, and the **ring**.
- **Thin backends** (`crates/padkit/src/platform`): SendInput, ViGEm and the
  foreground exe on Windows; CGEvent, IOHIDUserDevice and the frontmost app on the Mac.
- The controller is read with SDL3 on both, so the 2026 Steam Controller's
  grips and both pads mean the same thing everywhere.

## The ring

A profile's `ring` turns a stick into click-to-move: the pointer goes on a
circle around the character and the move input is sent.

```json
"ring": {
  "move": "L", "moveKey": "Mouse.Right", "moveRepeatMs": 110, "moveRadius": 0.16,
  "aim": "R", "aimRadius": [0.06, 0.4], "center": [0.5, 0.47], "deadzone": 0.22,
  "holdOffKeys": ["Q", "W", "E", "R", "D", "F"], "holdOffMs": 900
}
```

| Key | Meaning |
|---|---|
| `move`, `moveKey` | the stick that walks and the input it sends |
| `moveRepeatMs` | `0`: hold the move input (PoE's Move skill). N: tap it every N ms, and again at once on a turn of more than 20° (Dota, where a held button doesn't keep walking) |
| `moveRadius` | the circle's radius, as a fraction of the window height |
| `aim`, `aimRadius` | the stick that points without walking, nearest and farthest |
| `center` | where the character stands, as fractions of the window |
| `holdOffKeys`, `holdOffMs` | after one of these keys, no move taps for this long, or until a left click or Esc. A move click would cancel the spell you're aiming |

While aiming, tapped moves pause, so they never go to the aim point. With
both sticks at rest the trackpad keeps the pointer. A stick that a held layer
maps (Steam + right stick for volume) belongs to that layer.

## Commands

```
padkit agent [--layout FILE] [--log FILE] [--dry-run]
padkit check [--layout FILE]          # resolve for Windows and Mac, list notes
padkit show [PROFILE]                 # rows, layers, ring, as resolved
padkit status | monitor | reload | release | quit
padkit profile [NAME|auto]
```

The agent reloads the layout within a second of a save, keeps the last good
one if the new one has an error, and lets go of everything when the
controller disconnects (powering off while holding Steam can't leave the
Steam layer stuck).

## Windows

```
scripts\fetch-sdl3.ps1        # SDL3 3.4.22 (checksummed) into vendor\
scripts\install-windows.ps1   # build, install, take over from PadForge, start at logon
scripts\install-windows.ps1 -Uninstall   # hand the controller back to PadForge
```

Needs ViGEmBus for the virtual Xbox pad and HidHide, if the controller is
hidden from other apps. The script registers padkit with HidHide. Builds with
the `x86_64-pc-windows-gnu` toolchain; no Visual Studio needed.

## Mac

The backend in `platform/macos.rs` is still to be ported from padmac's
Output, System and VirtualPad sources. The engine, layout and Xbox report
encoding it needs are already shared and tested.

## Tests

`cargo test` runs padmac's engine tests (ported), the ring's Dota mode, the
pad slot and the Xbox report bytes, against `crates/core/tests/fixtures/layout.json`.

## License

[Apache-2.0](LICENSE). padkit contains no PadForge code (PadForge is
CC BY-NC-SA 4.0); it is built from padmac. SDL3 (zlib) is downloaded at build time, not vendored.
