# The layout file

`~/.config/padkit/layout.json`, on every system. `--layout FILE` or
`$PADKIT_LAYOUT` points somewhere else. The app edits this file and keeps
everything in it, so use either. The agent reloads it when you save; if there
is a mistake in it, it says so and keeps the last good one.
`padkit check` lists mistakes for macOS, Windows and Linux at once.

```json
{
  "settings": { "pointerSpeed": 1200 },
  "layers": {
    "Editing": { "hold": "L4", "map": { "X": "Mod+C", "Y": "Mod+V" } }
  },
  "profiles": [
    {
      "name": "Desktop",
      "default": true,
      "apps": ["any app"],
      "map": { "RightPad": "Pointer", "A": "Enter", "LeftStick": "Scroll" },
      "layers": ["Editing"]
    },
    { "name": "Gamepad", "apps": ["any game"], "gamepad": true }
  ]
}
```

Anything can have a `"note"`, which the app shows.

## Controls

`A B X Y LB RB LT RT View Menu Guide Share LS RS L4 R4 L5 R5`

- `LS` and `RS` press the sticks. `L4 R4 L5 R5` are grips and paddles. `Guide`
  is the Steam, Xbox, PS or Home button, and `Share` the one some pads have
  besides (`···` on a Steam Controller).
- `DPad`, `LeftStick`, `RightStick` are all four directions at once;
  `DPad.Up`, `LeftStick.Left` and so on are one.
- `LeftPad`, `RightPad` are the trackpads, and `RightPad.Click`,
  `RightPad.Tap` a press and a light touch. A controller with one touchpad has
  the right one.
- `X.Tap` is a short press of any button, when it has another job held.

## What they can do

| Written | Does |
|---|---|
| `"A"`, `"F5"`, `"Enter"`, `"Space"`, `"PageUp"`, `"Num4"`, `"VolumeUp"` | that key |
| `"Ctrl+Shift+Tab"` | keys together |
| `"Mod+C"` | Cmd on a Mac, Ctrl elsewhere |
| `"Cmd"`, `"Win"`, `"Super"` / `"Alt"`, `"Option"` | the same key, whatever you call it |
| `"LeftClick" "RightClick" "MiddleClick" "MouseBack" "MouseForward"` | mouse buttons |
| `"ScrollUp" "ScrollDown"` | one notch of the wheel, more while held |
| `"Overview" "ShowDesktop" "AppWindows" "Launcher" "Keyboard" "Back" "Forward"` | what each system calls it: Mission Control or Task View, Spotlight or Start |
| `"ControllerOff"` | turns a wireless Steam Controller off; other controllers ignore it |
| `"Xbox.A"`, `"Xbox.DPad.Up"`, `"Xbox.LT"`, `"Xbox.Guide"` … | the virtual pad |
| `["1", "Shift"]` | all of them |
| `null` | nothing, not even what a layer below does |
| `{ "mac": "Cmd", "other": "Alt" }` | by system: `mac`, `windows`, `linux`, `other` |

`Keyboard` opens the Accessibility Shortcut on macOS. Select only Accessibility
Keyboard under System Settings → Accessibility → Shortcut to toggle the
on-screen keyboard directly. Windows uses Win+Ctrl+O. Linux has no binding for
this action.

A whole stick or pad takes `Pointer`, `Scroll`, `ScrollVertical`,
`Xbox.LeftStick` or `Xbox.RightStick`. A stick or the D-pad also takes
`Arrows`, `WASD` or `Xbox.DPad`.

## Profiles

The app in front picks one, in this order: a profile that names it, the
[library](library.md)'s layout for that game, `"any game"`, `"any app"`, then
the one with `"default": true`.

| `apps` entry | Matches |
|---|---|
| `steam:Path of Exile 2` | the game's folder in any Steam library, on every system, Wine and Proton too |
| `Wow.exe` | a Windows program, wherever it is |
| `C:\Games\Wow.exe` | that one; wins over a bare name |
| `com.apple.Safari` | a Mac app |
| `/Applications/Safari.app`, `/usr/bin/firefox` | a path and what is inside it |

`padkit status` shows the name of the app in front, and the app's picker writes
these for you.

| Key | Meaning |
|---|---|
| `gamepad` | controls the map leaves out act as the same ones of an Xbox pad |
| `layers` | names of shared layers, or whole ones written in place |
| `settings` | settings for this profile only |
| `on` | only on these systems: `["mac", "linux"]` |
| `clickToMove` | below |

## Layers

| Key | Meaning |
|---|---|
| `hold` | on while this button is held |
| `delayMs` | not until it has been held this long, or another button is pressed |
| `toggle` | on at a press, off at the next |
| `cancelMs` | a toggle nothing was done with turns itself off |
| `in` | only while that other layer is on |
| `exclusive` | controls the layer leaves out do nothing, rather than their usual job |

The last layer you activate takes priority. What it leaves out falls to the one below, then to the
profile's map. A button held while the layers change stays silent until you let
go, so a held trigger never turns into a click.

## Click to move

For games where the character walks to where you click. A stick puts the pointer
on a circle around the character, and presses.

```json
"clickToMove": {
  "walk": "LeftStick", "with": "RightClick", "repeatMs": 110, "radius": 0.16,
  "aim": "RightStick", "aimRadius": [0.06, 0.4], "center": [0.5, 0.47],
  "pauseAfter": ["Q", "W", "E", "R"], "pauseMs": 900
}
```

- `repeatMs` 0 holds the button; more presses it that often, and at once when
  you turn.
- Distances are parts of the window's height. `center` is where the character
  stands.
- `aim` points without walking: nearer or farther with how far you push.
- After a `pauseAfter` key, walking waits for `pauseMs` or a left click, so a
  step doesn't cancel the spell you are aiming.

## Settings

Set global defaults in the top-level `"settings"` object. A profile can override them in its own `"settings"` object.

| Key | Default | Effect |
|---|---|---|
| `pointerSpeed` | 1000 | pixels for a slow swipe across a pad |
| `pointerAcceleration` | 1 | extra for a fast one |
| `stickPointerSpeed` | 1400 | pixels a second, stick all the way |
| `scrollSpeed` | 900 | pixels for a swipe, or a second of full stick |
| `naturalScroll` | true | on a pad, content follows the finger |
| `glide`, `glideFriction` | true, 4 | movement carries on after a flick, and how soon it stops |
| `stickDeadzone` | 0.15 | how far a stick moves before it counts |
| `stickPress`, `triggerPress` | 0.5, 0.35 | how far to press a key |
| `tapMs` | 250 | the longest press that is a `.Tap` |
| `padTapMs`, `padTapMotion` | 160, 0.03 | the longest touch that is a tap, and how still |
| `padClickPressure` | 0.10 | Steam Controller pad pressure (0–1); release below 65% of this point. Set 0 for hardware clicks only. |
| `padClickHaptics` | true | pulse the clicked side for 16 ms after a pad mouse-down, unless game rumble is playing |
| `idleMinutes` | 0 | 0 leaves shutdown to firmware; otherwise 1–120 idle minutes on a battery-powered 2026 Steam Controller. Input, reconnects and wake reset the timer. |
| `layerHaptics`, `scrollHaptics` | false | optional light pulses for layer changes and scrolling. Clicks and game rumble take priority. |
| `palmRejectMs` | 300 | after a thumb button or stick, how long a pad ignores a touch. The default Desktop profile sets 0 |
| `virtualGamepad` | true | request a virtual Xbox pad where the platform supports one |
| `suggestions` | true | use the library |
| `tickHz` | 250 | reads a second; needs a restart |
