# myBoard

A minimal keyboard and trackpad made from the devices you already carry. Your phone (or
Surface Duo, or iPad) types and points on your Mac, Windows or Linux computer over your own
local network. It's private: what you type goes only between your two devices, encrypted, and
nothing is kept.

Released under **myAI**, open source under MIT or Apache-2.0 (see [License](#license)).
The name and logo aren't covered by that license (see [TRADEMARKS.md](TRADEMARKS.md)).

## Shape

A full map of the project, file by file, is in **[INDEX.md](INDEX.md)**.

```
style/          The shared look and layouts, as plain files (see docs/DSL.md)
core/           myboard-core (Rust): every rule. Layouts, touches, gestures, the wire
                  format, pairing, encryption, privacy. Pure and tested.
ffi/            myboard-ffi: the core as Swift sees it (UniFFI)
shells/ios/     iPhone, iPad, Surface Duo: a thin SwiftUI app over the core
hosts/macos/    the Mac side: types and points for the phone (CGEvent)
hosts/windows/, hosts/linux/   next (SendInput / libei), on the same core
docs/           how it works and why; start with HOW_IT_STAYS_PRIVATE.md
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

**Milestone 3 (first pass): the iOS app and the Mac host.** The core gained `session` (a
whole connection on each side, in order) and `face` (what each key cap shows).
`shells/ios/` draws the board and sends what you type; `hosts/macos/` pairs and types it.
Next: try it on devices, then port the prototype's settings, preview pop-ups and one-handed
dock, and polish the Mac menu-bar app.

## Try it

On a Mac with Xcode, Homebrew and Rust (via rustup):

```bash
./shells/ios/setup.sh         # both halves: installs the Mac menu-bar app, then opens the iPhone app in Xcode
./shells/macos/install.sh     # the Mac side alone: rebuild and reinstall after each update
```

A keyboard icon appears in the Mac's menu bar, showing a QR code (run `install.sh` again after
each update; `cargo run -p myboard-mac` still works for debugging the host). Then run the **myBoard** scheme on your iPhone, tap the status at the top left, and scan
that QR code (or type its 6-digit code). The step-by-step walkthrough, with fixes for the
usual snags, is in [shells/macos/README.md](shells/macos/README.md#pair-your-phone). Details: [shells/ios/README.md](shells/ios/README.md) and
[hosts/macos/README.md](hosts/macos/README.md).

## Building and testing

You need Rust. Use rustup (`brew install rustup`, then see `shells/ios/README.md`): the iOS
app needs it rather than Homebrew's plain `rust`. From the repo root:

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

### Name and logo

The code is free to use under the licenses above, but the name "myBoard" and its logo are not
part of that license. If you publish your own build (in an app store or anywhere else), please
give it a different name and icon. The official store builds are what fund the developer
accounts and ongoing work. See [TRADEMARKS.md](TRADEMARKS.md) for the details.
