# padkit

Use a game controller as a mouse, keyboard or gamepad on macOS, Windows and Linux. Map a button in the app, then switch games. padkit picks the layout for the app in front.

[Download padkit](https://github.com/noahlincke/padkit/releases) · [Install](#install) · [Set up a Steam Controller](#steam-controller-2026) · [Edit a layout](docs/layout.md) · [Privacy](PRIVACY.md) · [Leave a tip](https://github.com/sponsors/noahlincke?frequency=one-time)

![A DualSense with each control labeled in the padkit editor](docs/images/app.png)

## Install

Choose the download for your computer. The version in each filename matches the release tag.

| System | Download | Setup |
| --- | --- | --- |
| macOS 13 or later, Apple silicon or Intel | `.dmg` | Drag padkit into Applications and open it there. [Grant both permissions](#mac-permissions). |
| Windows 10 or later, x64 | `.zip` | Extract the entire archive and run `install.cmd`. Enable Windows Firewall for Domain, Private and Public networks. The administrator prompt lets the installer add blocking rules for both programs. |
| Ubuntu or Debian, x86-64 or ARM64 | `.deb` | From your download folder, run `sudo apt install ./padkit_*.deb` with only the matching package in that folder. Open padkit from the app menu. |
| Other Linux systems with systemd | `.tar.gz` | Extract the archive and run `./install-linux.sh` inside it. The installer uses sudo for the device rules and `uinput`. |

**Homebrew on macOS** · [View the cask](https://github.com/noahlincke/homebrew-tap/blob/main/Casks/padkit.rb)

```sh
brew install --cask noahlincke/tap/padkit
```

Open padkit from Applications and [grant both permissions](#mac-permissions).

**Scoop on Windows** · [View the manifest](https://github.com/noahlincke/scoop-bucket/blob/main/bucket/padkit.json)

```powershell
scoop bucket add padkit https://github.com/noahlincke/scoop-bucket
scoop install padkit
```

The installer registers padkit at login and requests administrator approval for the firewall rules.

For source builds, follow the [build and install guide](CONTRIBUTING.md#build). To use an Xbox-compatible virtual controller, check the [platform requirements](#gamepad-output).

**Test the desktop layout.** Connect the controller and open padkit. Move the right stick or slide a thumb across the right trackpad. The pointer should move. In the editor, press a button to find it, then choose what it does. Hold a grip or Guide to see the controls on that layer.

padkit runs a background mapper at login. Closing the editor leaves it active. Use `padkit stop` to stop mapping and disable login startup. Use `padkit start` to enable both.

### Remove padkit

Run `padkit stop` before removing the app. On Windows, run `./install-windows.ps1 -Uninstall` in PowerShell from the extracted folder. For Scoop, use `scoop uninstall padkit`. On Linux, use `sudo apt remove padkit` for the Debian package or `./install-linux.sh --uninstall` for the archive. Stop the agent in each active user session before removing the Debian package. Log out and back in to clear existing device access. Your layout stays in your home folder.

### Mac permissions

Open **System Settings → Privacy & Security**. Allow padkit to control the pointer and press keys, then enable **Input Monitoring** so it can read the controller. The name of the first permission depends on macOS.

| macOS | Permission |
| --- | --- |
| 13–26 | Accessibility |
| 27.0–27.2 | Device Control and Data Access |
| 27.3 or later | System & App Protection Override |

If you limit access to selected apps, padkit can control only those apps. Open padkit’s Settings to check which permissions it needs.

### Steam Controller (2026)

1. Connect the controller over USB, Bluetooth or the Puck. For Bluetooth pairing, start with the controller off and hold **B + R1 + Steam** for five seconds. Select the controller in your computer’s Bluetooth settings.
2. Open padkit. Check the controller name in Settings. On the desktop, the right pad moves the pointer and the left pad scrolls. Press or tap the right pad to click.
3. Open a game. Check the selected profile in the editor. If one press gives two inputs, check for a second mapper such as Steam Input. For a game that depends on Steam Input, use `padkit stop` while playing.

Hold **Guide + Y** to turn off a wireless Steam Controller. To switch connections, start with the controller off.

| Hold for two seconds | Connection |
| --- | --- |
| A + R1 + Steam | Puck |
| B + R1 + Steam | Bluetooth |

Use L1 in place of R1 for a second slot. For a wired connection, hold Steam as you plug in the cable. Use Steam to pair a different Puck. See [Valve’s connection guide](https://help.steampowered.com/en/faqs/view/345E-F55E-E96C-E0CF).

On macOS, `padkit status` reports whether the Bluetooth connection is exclusive. Desktop and Wine profiles request exclusive access to prevent duplicate input. Native gamepad profiles share the controller with games. You can adjust trackpad pressure, haptics and idle power in [Settings](docs/layout.md#settings).

## Layouts

![Choosing an action for the X button](docs/images/editor.png)

The editor and the background mapper share `~/.config/padkit/layout.json`. Save a change in either the app or a text editor and the mapper reloads it. If a change is invalid, the mapper keeps the last working layout. `padkit check` explains the problem.

| Control | Desktop | Default game profile |
| --- | --- | --- |
| Left and right sticks | Scroll and move the pointer | Xbox sticks |
| Left and right triggers | Left and right click | Xbox triggers |
| A, B, X, Y | Enter, Escape, Backspace, Space | Xbox face buttons |
| D-pad and bumpers | Arrows and tab switching | Xbox D-pad and bumpers |
| Right trackpad or PlayStation touchpad | Move the pointer, tap or press to click | Same |
| Left trackpad | Scroll | Same |
| Hold L4 or R4 | Editing shortcuts or number keys | Same unless the layout overrides them |
| Hold Guide | Mouse buttons, media and window controls | Same |
| Tap Guide | Accessibility Shortcut on macOS, on-screen keyboard on Windows, unassigned on Linux | Xbox button |

Your app-specific mappings take priority over the [game library](docs/library.md). The library includes suggested layouts for strategy games, MMOs and other games that use a keyboard and mouse. Check them against your in-game bindings. Set `"suggestions": false` in `settings` to turn off automatic library profiles. You can copy a layout into your own file to customize it. Check the rules of online games before using a mapper.

**Try a small change.** This example maps X to Copy in the Desktop profile. `Mod` means Command on macOS and Control on Windows and Linux. Save this as `change.json`.

```json
{ "profiles": [{ "name": "Desktop", "map": { "X": "Mod+C" } }] }
```

```sh
padkit apply change.json --dry-run
padkit apply change.json
```

`apply` validates the result for all three systems and preserves unrelated mappings. To restore the default action, replace `Mod+C` with `Backspace` and apply the file again. See the [layout reference](docs/layout.md) or run `padkit guide` for editing instructions.

## Controllers

padkit uses [SDL3](https://libsdl.org) to read controllers. A layout skips controls your device lacks. The following models have dedicated drawings. Hardware testing focuses on the 2026 Steam Controller. Features vary by operating system, firmware and connection.

| Family | Models | Extra controls |
| --- | --- | --- |
| PlayStation | DualSense, DualShock 4 | Touchpad |
| PlayStation | DualSense Edge | Touchpad, two back buttons, two Fn buttons |
| Xbox | Series X/S, One | Share on supported models |
| Xbox | Elite | Four paddles over Bluetooth on macOS. Availability varies on Windows and Linux. |
| Steam | Steam Controller (2026), Steam Deck | Two trackpads, four grips |
| Steam | Steam Controller (2015) | Two trackpads, two grips |
| Steam | HORIPad for Steam | Four extra buttons |
| Nintendo | Switch Pro Controller | Capture |
| 8BitDo | Ultimate 2, Pro 3 | Four extra buttons |
| 8BitDo | Ultimate 2C, Pro 2 | Two extra buttons |
| Flydigi | Vader, Apex | Four back buttons |

![One layout on a Steam Controller, DualSense, Xbox Elite and Switch Pro Controller](docs/images/controllers.png)

Other [SDL controllers](https://github.com/libsdl-org/SDL/blob/main/src/joystick/controller_list.h) use a generic drawing. If a control is missing, [add a mapping](CONTRIBUTING.md#add-a-controller) or [report the model, connection and OS](https://github.com/noahlincke/padkit/issues).

**Compatibility limits.** On macOS, use Bluetooth for Xbox controllers. The sandbox excludes the service needed for wired Xbox and Xbox 360 controllers. Switch 2 controllers require a USB library that padkit does not include. On Linux, app detection works through X11 and XWayland. Native Wayland windows use the default profile.

## Gamepad output

Windows needs [ViGEmBus](https://github.com/nefarius/ViGEmBus/releases) for virtual Xbox output. Linux uses `uinput` and supports rumble. On macOS, native games can read a shared physical controller. The Mac release does not create a system-wide virtual Xbox pad.

### Wine games on macOS

For a Windows game in a Sikarugir or Wineskin wrapper, padkit can supply a virtual Xbox controller through a small SDL2 library. Download the source archive for your padkit release and install Apple’s command line tools. Quit Steam and all games in the wrapper. From the extracted source folder, run

```sh
scripts/install-wine-pad.sh "/Applications/Steam (Windows).app"
```

Restart the wrapper and select a gamepad profile. To remove the library, quit the wrapper, run the same script with `--uninstall` before the path, and restart the wrapper. The [library](wine/sdl2-shim.c) runs inside Wine, outside padkit’s sandbox.

**Troubleshooting a game launch?** [Winetaster](https://github.com/noahlincke/winetaster) checks a Steam game’s graphics requirements, observes a Wine launch and creates Finder shortcuts for Sikarugir. Both tools work independently. padkit never sends your controller data or layouts to Winetaster.

## Commands and privacy

On a Mac installed from the disk image, use `/Applications/padkit.app/Contents/MacOS/padkit` for the commands below. On Windows, the installer puts `padkit.exe` in `%LOCALAPPDATA%\padkit\bin`.

| Command | Purpose |
| --- | --- |
| `padkit` | Open the layout editor |
| `padkit status` | Check the active controller, profile, foreground app and missing permissions |
| `padkit verify` | Check OS restrictions on the running agent |
| `padkit show [PROFILE\|GAME]` | Read a profile or library layout |
| `padkit monitor` | See button presses and the resulting actions |
| `padkit --help` | List commands |

padkit has no accounts, telemetry or built-in update checks. The [privacy guide](PRIVACY.md) explains the OS protections and their limits.

## Contribute

[The core](crates/core) turns controller input and the active profile into actions. [The background agent](crates/padkit/src/agent.rs) applies them through the platform backend. The editor runs separately and saves changes to the layout file.

[Contributing](CONTRIBUTING.md) · [Game library](library) · [Apache-2.0 license](LICENSE) · SDL3 (zlib) · Inter (OFL)
