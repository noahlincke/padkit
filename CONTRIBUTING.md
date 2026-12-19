# Contributing

Adding [a game](docs/library.md) is the easiest start. Your own layout belongs
in your own dotfiles; `layouts/default.json` is what new users start with, so a
change there should suit most people.

## Add a controller

padkit reads controllers through SDL3, so any that SDL knows already works. Run
`padkit devices` with yours connected.

**A button is wrong or missing, or it says `joystick`.** It needs a mapping:

1. Make the line with SDL's `testcontroller` or Steam's controller setup. It
   looks like `GUID,Name,a:b0,b:b1,...,platform:Mac OS X,`.
2. Add it to [`controllers/mappings.txt`](controllers/mappings.txt). Grips are
   SDL's paddles: R4 is `paddle1`, L4 `paddle2`, R5 `paddle3`, L5 `paddle4`.
3. Reinstall and try every button with `padkit monitor`.
4. If it needs raw access on Linux, as controllers with their own SDL driver do,
   add its maker to [`60-padkit.rules`](packaging/linux/60-padkit.rules).
5. Add it to the list in the [README](README.md#controllers).
6. Open a pull request with the output of `padkit devices`, how it was connected
   and your system's version. Send the line to SDL too, so every game gets it.

**The picture is of another controller.** Add a drawing to `MODELS` in
[`ui/pad.rs`](crates/padkit/src/ui/pad.rs): half an outline, and where each
control sits. Look at it without a window, or the controller:

```
cargo run -- picture pad.png ":Desktop:DualSense"
cargo run -- picture pad.png ":Desktop:DualSense:#Editing:X"   a layer, and a control's editor
```

## Build

Rust, and SDL3 from `scripts/fetch-sdl3.sh` (`.ps1` on Windows). On macOS,
install CMake and the Xcode command line tools first. The script builds a
universal SDL with opt-in exclusive access for Valve's Bluetooth 28de:1303.

- **Linux** needs `packaging/linux-build-packages.txt` installed first.
- **Windows** uses `rustup default stable-x86_64-pc-windows-gnu`, so no Visual
  Studio.

```
cargo test
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo run -- agent --dry-run     print what it would press instead of pressing it
```

On Linux, `PADKIT_TEST_UINPUT=1 PADKIT_TEST_X11=1 cargo test` also tries real
virtual devices and a real X server.

## Rules

- What can be decided without the system goes in `crates/core`, with a test.
  System calls stay in `crates/padkit/src/platform/`.
- No network code, ever, and no dependency with any. Every new dependency fails
  `scripts/prove-offline.sh` until it is reviewed and on the list there.
- Widening a seal needs a reason in the pull request and a line in
  [PRIVACY.md](PRIVACY.md).

## When the seal breaks something

A system update may need padkit to talk to something new. On macOS, this shows
what was refused, while you make it fail:

```
/usr/bin/log stream --style compact --predicate 'eventMessage CONTAINS "deny(1)"'
```

Then add the one service to the list in `seal_macos.rs`, with what it is for. On
Linux, `strace -f -e status=failed padkit agent` shows the same.

## Release

1. Set the version in `Cargo.toml`, run `cargo check`, commit.
2. Push a tag: `git tag v1.2.3 && git push origin v1.2.3`.
3. The [release workflow](.github/workflows/release.yml) drafts a release with
   every download. Try them, then publish it.
4. The release also carries `padkit.rb` and `padkit.json`, filled in by
   `scripts/package-manifests.sh`. Copy them to `Casks/padkit.rb` in
   `noahlincke/homebrew-tap` and `bucket/padkit.json` in `noahlincke/scoop-bucket`:
   `brew install noahlincke/tap/padkit`, `scoop bucket add padkit
   https://github.com/noahlincke/scoop-bucket` then `scoop install padkit`.

The Mac app opens without warnings only if it is notarized, which takes a paid
Apple Developer account and five repository secrets:

| Secret | Where from |
|---|---|
| `MACOS_CERTIFICATE` | a *Developer ID Application* certificate, exported with its key from Keychain Access as `.p12`, then `base64 -i FILE` |
| `MACOS_CERTIFICATE_PASSWORD` | the password you gave that file |
| `NOTARY_KEY` | App Store Connect → Users and Access → Integrations: a key with the Developer role; the text of the `.p8` |
| `NOTARY_KEY_ID`, `NOTARY_ISSUER` | shown next to it |

Without them the workflow still makes the app, and says it isn't notarized.
Changing who signs it makes macOS ask for the permissions once more.
