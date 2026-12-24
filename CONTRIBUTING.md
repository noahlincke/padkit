# Contributing

Adding [a game](docs/library.md) is the easiest start. Your own layout belongs
in your own dotfiles. Changes to `layouts/default.json` affect everyone who creates a layout.

## Add a controller

Connect the controller and run `padkit devices` to check how SDL3 identifies it.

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
cargo run -- picture pad.png ":Desktop:DualSense:#Editing:X"   # layer and control editor
```

## Build

Install [Rust](https://rustup.rs) and run the commands from the repository root. Use the build script to prepare SDL3 for development. Run the installer only if you want to set up the background agent at login.

| System | Requirements | Prepare SDL3 | Install from source |
| --- | --- | --- | --- |
| macOS | CMake and Xcode command line tools | `scripts/fetch-sdl3.sh` | `scripts/install-macos.sh` |
| Windows | `stable-x86_64-pc-windows-gnu` Rust toolchain | `scripts/fetch-sdl3.ps1` | `scripts/install-windows.ps1` |
| Linux | [Development packages](packaging/linux-build-packages.txt) | `scripts/fetch-sdl3.sh` | `scripts/install-linux.sh` |

The Mac build enables opt-in exclusive access for Valve’s Bluetooth device `28de:1303`. Review the installer comments for login, signing, firewall and device changes. To remove a source install, pass `--uninstall` to the shell script or `-Uninstall` to the PowerShell script. The layout stays in place.

```
cargo test --locked
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo run -- agent --dry-run     # print mapped actions
```

On Linux, `PADKIT_TEST_UINPUT=1 PADKIT_TEST_X11=1 cargo test` also tries real
virtual devices and a real X server.

## Rules

- What can be decided without the system goes in `crates/core`, with a test.
  System calls stay in `crates/padkit/src/platform/`.
- Keep network code out of the mapper. Review dependencies and update the runtime or build allowlist in `scripts/prove-offline.sh`.
- Widening a seal needs a reason in the pull request and a line in
  [PRIVACY.md](PRIVACY.md).
- Follow [Google’s timeless documentation guidance](https://developers.google.com/style/timeless-documentation). Describe how to use the feature. Keep compatibility requirements in the guide and change history in release notes.

## When the seal breaks something

On macOS, reproduce the issue while monitoring denied requests with the following command.

```
/usr/bin/log stream --style compact --predicate 'eventMessage CONTAINS "deny(1)"'
```

Then add the one service to the list in `seal_macos.rs`, with what it is for. On
Linux, `strace -f -e status=failed padkit agent` shows the same.

## Release

1. Set the workspace version in `Cargo.toml`. Run `cargo check` and commit the matching lockfile. Check the macOS, Windows and Linux builds on the release commit.
2. Push a tag with the same version, such as `v1.2.3`. The [release workflow](.github/workflows/release.yml) creates a draft.
3. Check all six downloads against `SHA256SUMS`. Test installation, controller detection, `padkit verify` and removal on each platform. Verify notarization on the downloaded Mac app.
4. Publish the release and check that an unauthenticated download works. Copy the attached `padkit.rb` to `Casks/padkit.rb` in `noahlincke/homebrew-tap` and `padkit.json` to `bucket/padkit.json` in `noahlincke/scoop-bucket`.
5. Test `brew install noahlincke/tap/padkit` and `scoop bucket add padkit https://github.com/noahlincke/scoop-bucket` followed by `scoop install padkit` on clean machines.

The Mac app opens without warnings only if it is notarized, which takes a paid
Apple Developer account and five repository secrets:

| Secret | Where from |
|---|---|
| `MACOS_CERTIFICATE` | a *Developer ID Application* certificate, exported with its key from Keychain Access as `.p12`, then `base64 -i FILE` |
| `MACOS_CERTIFICATE_PASSWORD` | the password you gave that file |
| `NOTARY_KEY` | App Store Connect → Users and Access → Integrations: a key with the Developer role; the text of the `.p8` |
| `NOTARY_KEY_ID`, `NOTARY_ISSUER` | shown next to it |

An unsigned build lacks Apple notarization.
Changing who signs it makes macOS ask for the permissions once more.
