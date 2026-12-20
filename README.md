# padkit

Your controller on macOS, Windows and Linux, from one layout file. padkit maps
every button, stick, trigger, grip and trackpad to keys, the mouse, or a
virtual Xbox pad, and switches layouts by itself when you switch games.

![The app: a DualSense with what each control does](docs/images/app.png)

- **See it, click it, change it.** The app draws your controller with what
  every control does. Click one, or press it, and pick something else.
- **Knows your games.** It finds the games you have installed, and has
  [layouts for more than 80](library/games.json) that apply by themselves:
  strategy games that only know a mouse, MMOs, or a D-pad on the grips where
  your thumb can't leave the stick.
- **Layers.** Hold a button and every other button does something else.
- **Your controller, all of it.** PlayStation, Xbox, Nintendo, Steam, 8BitDo and
  [many more](#controllers), with their trackpads, paddles and extra buttons.
- **It can't send anything anywhere.** A mapper needs permissions that could
  record what you type. So before it reads a single button, padkit has the
  system cut it off from the network for good. Check with `padkit verify`, or
  without trusting padkit: [PRIVACY.md](PRIVACY.md).

![Picking what X does](docs/images/editor.png)

## Controllers

One layout works on all of them: controls yours doesn't have are skipped. The
app draws these as they are, with their own button names:

| | | Beyond the usual buttons |
|---|---|---|
| **PlayStation** | DualSense, DualShock 4 | touchpad, as a trackpad |
| | DualSense Edge | touchpad, two back buttons, two Fn buttons |
| **Xbox** | Series X\|S, One | Share |
| | Elite | four paddles* |
| **Steam** | Steam Controller (2026) | two trackpads, four grips |
| | Steam Controller (2015) | two trackpads, two grips |
| | Steam Deck's own controls | two trackpads, four grips |
| | HORIPad for Steam | four extra buttons |
| **Nintendo** | Switch Pro Controller | Capture |
| **8BitDo** | Ultimate 2, Pro 3 | four extra buttons |
| | Ultimate 2C, Pro 2 | two extra buttons |
| **Flydigi** | Vader, Apex | four back buttons |

These work too, drawn as an Xbox or Switch pad: Joy-Cons, 8BitDo SN30 Pro,
Stadia, Luna, NVIDIA Shield, and
[hundreds more](https://github.com/libsdl-org/SDL/blob/main/src/joystick/controller_list.h)
from Logitech, Razer, PowerA, PDP, Hori, Nacon and others. If yours isn't known,
[adding it](CONTRIBUTING.md#add-a-controller) takes one line.

![The same layout on a Steam Controller, DualSense, Xbox Elite and Switch Pro Controller](docs/images/controllers.png)

Not yet:

- **Xbox controllers on a cable, on a Mac**, and the Xbox 360's. macOS only hands
  those out through a service padkit's seal shuts off. Bluetooth works.
- **Switch 2 controllers.** They need a USB library padkit doesn't ship.

padkit reads controllers with [SDL3](https://libsdl.org), as many games do, so
this list is what SDL supports. By hand, so far, only the 2026 Steam Controller
has been tried for long. [Tell us](../../issues) how yours does.

### Steam Controller: off, Bluetooth and Puck

**Guide + Y** turns it off at once, as in Steam. To switch how it connects, do
that, then hold:

| | 2 seconds | 5 seconds |
|---|---|---|
| **A + R1 + Steam** | Puck | |
| **B + R1 + Steam** | Bluetooth | Bluetooth, pairing anew |

L1 instead of R1 is a second slot of each, for another computer. By
[Valve's list](https://help.steampowered.com/en/faqs/view/345E-F55E-E96C-E0CF), it
only switches while turning on, so this can't be one step. The exception is the
cable: hold Steam as you plug it in. Pairing with another Puck takes Steam, once.
padkit picks the controller up again by itself, however it connects.

\* Over Bluetooth on a Mac. Windows and Linux don't always pass them on.

## Install

Downloads are on the [releases page](../../releases). Package managers keep it
up to date; padkit itself never checks.

| | |
|---|---|
| macOS | `brew install noahlincke/tap/padkit` |
| Windows | `scoop bucket add padkit https://github.com/noahlincke/scoop-bucket`, then `scoop install padkit` |
| Ubuntu, Debian | the `.deb`: `sudo apt install ./padkit_*.deb` |

**macOS 13 or later.** Open the `.dmg`, drag padkit to Applications and open it
from there. It asks for two permissions, one after the other, and seals itself
once it has both:

1. To press keys and move the pointer. Apple keeps renaming this one:

   | macOS | Under System Settings → Privacy & Security |
   |---|---|
   | 27.3 and later | **System & App Protection Override** |
   | 27.0 to 27.2 | **Device Control and Data Access** |
   | 26 and earlier | **Accessibility** |

2. **Input Monitoring**, to read the controller.

From 27.3, macOS warns that an app with the first one could read and export
everything on your Mac, and offers to limit it to apps you choose. padkit works
in whichever app is in front, so it needs all of them. The warning is fair: it's
what the permission allows, and why [padkit seals itself](PRIVACY.md). A count in
the menu bar also shows when apps use it, padkit included.

If macOS says it can't check the app, that release isn't
notarized: allow it under System Settings → Privacy & Security, or build it.

**Windows 10 or later.** Unzip it and run `install.cmd`. One administrator
prompt adds the firewall rules that block padkit's network. The virtual pad
needs [ViGEmBus](https://github.com/nefarius/ViGEmBus/releases).

**Linux** with systemd. The `.deb` brings the udev rules that let you use your
controller and `/dev/uinput`; then open padkit from your menu, or run
`padkit start`. Elsewhere, unpack the `.tar.gz` and run `./install-linux.sh`,
which asks for sudo once for the same rules.

Wherever padkit came from, `padkit start` runs it now and at every login, and
sets that up first if nothing has.

**From source**, on any of them: [Rust](https://rustup.rs), then
`scripts/install-macos.sh`, `scripts\install-windows.ps1` or
`scripts/install-linux.sh` (which needs
[these packages](packaging/linux-build-packages.txt)). Each script says at its
top exactly what it changes, and takes it all back with `--uninstall`
(`-Uninstall` on Windows).

On macOS, `padkit status` shows whether the 2026 Steam Controller over
Bluetooth is exclusive to padkit. Desktop and Wine profiles request exclusive
access to prevent duplicate Steam Input. Native `gamepad: true` profiles
switch back to shared access so games can read the controller directly.
If access is shared and input doubles, quit native Steam.

## Out of the box

| | In apps | In games |
|---|---|---|
| Sticks | left scrolls, right moves the pointer | an Xbox pad's |
| Triggers | left and right click | an Xbox pad's |
| A B X Y | Enter, Esc, Backspace, Space | an Xbox pad's |
| D-pad, bumpers | arrows, previous and next tab | an Xbox pad's |
| Right trackpad, or a PlayStation touchpad | moves the pointer; tap or press to click | the same |
| Left trackpad | scrolls | the same |
| Hold L4 / R4, if it has them | copy, paste, undo, tabs / the number keys | the same, or what the game's layout says |
| Hold Guide | clicks, media, windows; RB and LB switch apps | the same |
| Guide + Y | turns a Steam Controller off | the same |
| Tap Guide | the on-screen keyboard | the Xbox button |

Change it in the app or in `~/.config/padkit/layout.json`, which looks like
this and reloads when you save it:

```json
{ "name": "Desktop", "apps": ["any app"],
  "map": { "RightStick": "Pointer", "LeftStick": "Scroll", "A": "Enter", "X": "Mod+C" } }
```

[docs/layout.md](docs/layout.md) explains all of it. The file is the same on
every system (`Mod` is Cmd on a Mac and Ctrl elsewhere), so it can live in your
dotfiles. The library belongs to everyone:
[adding a game](docs/library.md) takes a line.

### Or have an agent do it

`padkit guide` prints all an AI agent needs to know, and `padkit apply` takes
the part of a layout it writes. It changes only what that part names, checks it
for every system first, says what changed, and can run any number of times:

```
echo '{ "profiles": [{ "name": "Desktop", "map": { "X": "Mod+C" } }] }' | padkit apply -
```

## Commands

```
padkit                      open the app
padkit start | stop         run it now and at every login, or no longer
padkit status               what it sees and what is in the way
padkit verify               ask the system what it may not do
padkit check                find mistakes in the layout, for every system
padkit apply FILE           fold part of a layout into yours
padkit show [PROFILE|GAME]  what a profile does, as text
padkit monitor              print what you press and what that does
```

`padkit --help` lists the rest. On a Mac without the script, the program is
`/Applications/padkit.app/Contents/MacOS/padkit`.

## The virtual Xbox pad

| | How | Needs |
|---|---|---|
| Windows | ViGEm | [ViGEmBus](https://github.com/nefarius/ViGEmBus/releases) |
| Linux | uinput, with rumble | the udev rule the installer adds |
| macOS, Wine games | a small library inside the wrapper | `scripts/install-wine-pad.sh` |
| macOS, everything | IOHIDUserDevice | an entitlement only Apple gives out, or SIP and AMFI off |

`scripts/install-wine-pad.sh [WRAPPER.app]` adds one file to a
Sikarugir/Wineskin wrapper, built from [`wine/sdl2-shim.c`](wine/sdl2-shim.c),
and `--uninstall` deletes it. Restart the wrapper after either.

## Known limits

- On Linux, padkit sees which app is in front through X11. Games run through
  it, or through XWayland, as Steam's do. A native Wayland window can't be
  told apart from any other, so it gets the default profile.
- Some online games' anti-cheat forbids anything that presses keys for you,
  and that can include a mapper. Check the game's rules first.

## How it works

```
controller ─SDL3─▶ input ─▶ engine ─▶ keys, mouse, wheel, system actions
                              ▲   └──▶ virtual Xbox pad
 layout.json, library ─▶ profile ◀─ the app in front
```

- [`crates/core`](crates/core) makes every decision and calls no system, so
  its tests run anywhere: the layout, layers, trackpads, matching games.
- [`crates/padkit`](crates/padkit) is the program: the agent that runs in the
  background, and the app, which is a separate process that only edits a file.
  What differs between systems is in `platform/`, next to each one's seal.
- [`library`](library) holds the games and their profiles.

[CONTRIBUTING.md](CONTRIBUTING.md) says how to add a controller, a game or
code.

## License

[Apache-2.0](LICENSE). It ships SDL3 (zlib) and the Inter typeface (OFL).
