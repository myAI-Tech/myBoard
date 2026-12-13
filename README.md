# myBoard

A minimal keyboard and trackpad made from the devices you already carry. Your phone (or
Surface Duo, or iPad) types and points on your Mac, Windows or Linux computer over your own
local network. It's private: what you type goes only between your two devices, encrypted, and
nothing is kept.

Released under **myAI**, open source under MIT or Apache-2.0 (see [License](#license)).

## Shape

```
style/          The shared look and layouts, as plain files (see docs/DSL.md)
  themes/*.toml   colours, key shape, top bar, feel
  boards/*.toml   one file per keyboard layout (halves, rows, key sizes, layers, trackpad)
  boards/index.toml  which board each posture (slab, duo-open, ...) uses
core/           myboard-core (Rust): everything that isn't drawing or OS input
                  DSL parser, layout engine, touch/mode reducer, wire protocol,
                  pairing, the encrypted channel, privacy rules. Pure and tested.
shells/ios/     iPhone, iPad, Surface Duo: a thin SwiftUI app over the core (UniFFI)
hosts/macos/    the computer side: a small tray app that pairs and types/clicks
hosts/windows/    (CGEvent / SendInput / uinput), one per OS, all on the core
hosts/linux/
docs/           DSL.md (the board and theme files), HOW_IT_STAYS_PRIVATE.md (pairing,
                encryption and the wire format in plain words), PRIVACY.md (the guarantees
                and where each is enforced), BRIDGE.md (the USB dongle spec and Mac shipping),
                DEVICE_NOTES.md (what the hardware taught us), REAR_TRACKPAD.md (the open
                Duo's back screen as trackpad, thumbs on the keys); DESIGN.md to come
prototype/swift/  the Duo Keys Swift prototype, kept as reference until replaced
```

Scope on purpose: keyboard, trackpad, pairing, privacy. Nothing else for now.

## Status

Started 2026-12-12 from the Duo Keys prototype in Unfold Adventures (Swift), which works end
to end on a Surface Duo and a Mac.

**Milestone 1 (done): the Rust core.** `core/` (`myboard-core`) ports the prototype's pure code
and its tests:

| module      | what it does                                                                 |
|-------------|------------------------------------------------------------------------------|
| `keys`      | every key: board-file name, USB HID usage, what it types, Mac key code       |
| `dsl`       | reads and checks board files and the posture index; resolves inherited layers |
| `theme`     | reads and checks theme files (colour tokens, key style, bar, feel)           |
| `layout`    | (board, screen, reserved rects) -> a rectangle per key, plus trackpad areas  |
| `input`     | the touch reducer: (state, touch) -> (new state, messages to send)           |
| `protocol`  | the versioned wire format (Hello, Key, Pointer, Button, Scroll, Ping)        |

**Milestone 2 (done): the encrypted channel**, also in the core. How it works, in plain words:
[docs/HOW_IT_STAYS_PRIVATE.md](docs/HOW_IT_STAYS_PRIVATE.md).

| module      | what it does                                                                 |
|-------------|------------------------------------------------------------------------------|
| `pairing`   | 6-digit code -> a strong key both devices keep (SPAKE2, then confirmations)  |
| `channel`   | each connection: a Noise `NNpsk0` handshake on that key, then sealed frames  |
| `privacy`   | local-network check, log redaction, what may arrive unencrypted              |

Protocol version 2 adds the handshake frames (Pair, Confirm, Noise, Sealed, Name).

Next: the iOS shell and the macOS host on top of the core.

## Building and testing

You need Rust (`brew install rust`, or rustup). From the repo root:

```bash
cargo test
```

The tests include layout snapshots (`core/tests/snapshots/`): each board laid out at the Duo,
iPhone Air and iPad sizes, as text. If you change a board or the layout engine on purpose,
accept the new layouts with `UPDATE_SNAPSHOTS=1 cargo test` and read the diff.

To read the code's documentation in a browser:

```bash
cargo doc --open -p myboard-core
```

## Contributing

Issues and pull requests are welcome. Run `cargo test` (and `cargo fmt` and `cargo clippy`)
before sending a change, and update `docs/` in the same commit when behaviour or a file
format changes. Privacy is part of the design: read `docs/PRIVACY.md` before touching
anything that handles input or the network.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion
in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above,
without any additional terms or conditions.
