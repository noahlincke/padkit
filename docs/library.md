# The game library

[`library/games.json`](../library/games.json) lists games padkit has a layout
for. When one comes to the front and your own layout doesn't name it, its
profile applies by itself. In the app it shows up under Games, where you can
copy it into your layout and change it. `"suggestions": false` turns all this
off.

Most profiles use AI-generated suggestions based on each game’s default keys.
Test the bindings in game and report any mismatch with the action you expected.

## Add a game

1. Look it up: `scripts/check-library.py 1245620`, with the number from its
   Steam store address. That prints its folder and whether it takes a
   controller by itself.
2. Add a line to `library/games.json`, in alphabetical order:

   ```json
   { "name": "Elden Ring", "steam": 1245620, "folders": ["ELDEN RING"], "profile": "gamepad-grips" }
   ```

3. `cargo test`, reinstall, and play it.

| Key | |
|---|---|
| `folders` | its folder under `steamapps/common` |
| `exe` | its program, for copies that aren't from Steam; leave out common names like `game.exe` |
| `mac` | its Mac bundle id |
| `profile` | a file in [`library/profiles`](../library/profiles) |
| `map`, `note` | what this game changes about that profile |

A game needs no entry if the plain Xbox pad every game gets already suits it.

## The profiles

| | For |
|---|---|
| `gamepad` | games with controller support; the right pad is a mouse, as in every profile |
| `gamepad-grips` | the same, with the D-pad on the grips too: flasks, items, emotes, stratagems while running |
| `strategy` | mouse games with a map to move around: 4X, real-time strategy, city builders |
| `pointer` | games that are all clicks |
| `shooter` | first-person games that only know a keyboard and mouse |
| `mmo-hotbar` | number keys on the buttons, menus and more numbers on layers |
| `dota2`, `poe1`, `wow` | one game each, with its own keys |

They are written as in [layout.md](layout.md), and use the layers in
[`library/layers.json`](../library/layers.json). A game with keys of its own can
have its own file. Say in its `note` what the buttons do and what to set in the
game.
