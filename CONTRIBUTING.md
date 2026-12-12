# Contributing

## Add a controller

padkit reads controllers through SDL3, so any controller SDL knows should
already work. Run `padkit devices` with yours connected:

- **It says `gamepad`** and prints a mapping: it works. If a button is wrong
  or missing, fix the mapping as below.
- **It says `joystick`** and prints a GUID: it needs a mapping.

To add or fix a mapping:

1. Make the line with SDL's `testcontroller`, or Steam's controller setup. It
   looks like `GUID,Name,a:b0,b:b1,...,platform:Mac OS X,`.
2. Add it to [`controllers/mappings.txt`](controllers/mappings.txt).
3. `cargo test`, reinstall, and check every button with `padkit monitor`.
4. Open a pull request with the `padkit devices` output, how it was connected
   (USB, dongle or Bluetooth) and your OS version.

Grips map to SDL's paddles: R4 is `paddle1`, L4 `paddle2`, R5 `paddle3`, L5
`paddle4`. With one touchpad, it is padkit's right pad, the pointer.

A controller that needs more than a mapping belongs in SDL, where every game
gets it too.

## Code

- `cargo test`, and `cargo clippy --all-targets -- -D warnings`.
- What can be decided without the OS goes in `crates/core`, with a test.
  OS calls stay in `crates/padkit/src/platform/`.
- padkit has no network code, and takes none. A new dependency fails
  `scripts/prove-offline.sh` until it is reviewed and added to the list there.
- Personal layouts live in your own dotfiles. `layouts/default.json` is what
  new users start with, so changes to it should suit most people.
