# A map of myBoard

Where everything is, what each piece does, and where to start reading. For what myBoard *is*,
see [README.md](README.md).

## The idea in one picture

```
 phone (iPhone, iPad, Duo)                              computer (Mac; Windows, Linux next)
+---------------------------+                         +-----------------------------+
| shells/ios   SwiftUI app  |                         | hosts/macos   Rust program  |
|   draws, reads fingers,   |                         |   reads the socket, posts   |
|   moves bytes             |                         |   keys and clicks (CGEvent) |
|            |              |   local network only,   |            |                |
| ffi/  UniFFI bridge       |   encrypted (Noise)     |            |                |
|            |              | <---------------------> |            |                |
| core/  myboard-core       |                         | core/  myboard-core         |
|   every rule, pure, tested|                         |   the same rules            |
+---------------------------+                         +-----------------------------+
            ^                                                      ^
            +------------- style/  boards, theme, gestures --------+
```

One Rust core holds every rule. The apps around it are thin: they draw, listen and move
bytes, and ask the core what to do.

## Folders

| folder | what it is | start with |
|---|---|---|
| [`core/`](core/) | `myboard-core`, the Rust library with every rule: layouts, touches, gestures, the wire format, pairing, encryption, privacy checks. Pure functions, no I/O. | [`core/src/lib.rs`](core/src/lib.rs): a table of its modules |
| [`core/tests/`](core/tests/) | tests that use the core from outside: every board can type all of ASCII, layout snapshots, exact protocol bytes, whole connections | [`session.rs`](core/tests/session.rs) |
| [`ffi/`](ffi/) | `myboard-ffi`, the bridge that lets Swift (and later Kotlin) call the core, made with UniFFI | [`ffi/src/lib.rs`](ffi/src/lib.rs) |
| [`shells/ios/`](shells/ios/) | the iPhone / iPad / Duo app (SwiftUI). `./shells/ios/setup.sh` installs the Mac app, then opens this one in Xcode; `shells/team.sh` keeps your signing team for both | [`shells/ios/README.md`](shells/ios/README.md) |
| [`shells/macos/`](shells/macos/) | the Mac menu-bar app: runs the host, shows the pairing QR code. Install or update it with `./shells/macos/install.sh`; open it in Xcode with `./shells/macos/setup.sh` | [`shells/macos/README.md`](shells/macos/README.md) |
| [`shells/icon/`](shells/icon/) | `make-icons.py`: draws the app icons (the smiling "my" keyboard: light, dark and tinted) into both apps' asset catalogs | the script's header |
| [`hosts/macos/`](hosts/macos/) | `myboard-mac`, the Mac side. Run it with `cargo run -p myboard-mac` | [`hosts/macos/README.md`](hosts/macos/README.md) |
| [`style/`](style/) | the shared look as plain files: `boards/*.toml` (layouts), `themes/default.toml` (colours, sizes, feel), `gestures.toml` (two-handed gestures), `words/en.txt` (swipe typing's word list, its source and licence in `words/README.md`) | [`docs/DSL.md`](docs/DSL.md) |
| [`docs/`](docs/) | how things work and why (see below) | [`HOW_IT_STAYS_PRIVATE.md`](docs/HOW_IT_STAYS_PRIVATE.md) |
| [`prototype/`](prototype/) | the original Swift prototype (Duo Keys) and its screenshots, kept as a reference until everything is ported | [`prototype/swift/README.md`](prototype/swift/README.md) |
| `.github/workflows/` | CI: format, lint and test on Linux and macOS for every push | |

Generated and never committed: `target/` (Rust builds), `shells/ios/Generated/` (the core
built for iOS and its Swift API), `shells/ios/myBoard.xcodeproj` (from `project.yml`).

## The core's modules

| module | what it does |
|---|---|
| `keys` | every key: its name in board files, USB HID code, what it types, Mac key code |
| `geometry` | points, sizes, rectangles |
| `dsl` | reads and checks board files; which board each posture uses |
| `theme` | reads and checks the theme file |
| `layout` | (board, screen, camera and hinge) -> a rectangle for every key, and the pointing stick ringed round the closed Duo's camera |
| `arrange` | the person's own arrangement on top: a mode (bridge, split, one hand, full screen, hex: a honeycomb), then moved, resized, split or joined, the thumb-arc shape (each half bent round its thumb), the one-handed arc (the whole board round one thumb, upright), the island round the closed Duo's camera, trackpad areas in the free glass |
| `tiles` | the free glass round the keys, in spots (above, below, sides, between; never on the hinge): each holds a stack of up to three pieces (trackpad, Touch Bar with esc and F1 to F12, media keys, gesture keys, or nothing), the last dropping off first when space runs out; buttons are laid out in the grid that gives the biggest buttons |
| `handles` | hold G+H (split or wider) or 1+0 (taller or shorter keys) and drag: arranging straight from the keys |
| `face` | what each key's cap shows right now (layer, Shift) |
| `reach` | which characters a board can type (every board must type all of ASCII) |
| `input` | the front screen: touches in, key presses and pointer moves out; the pointing stick steers while you lean on it |
| `rearpad` | the open Duo's back screen as a trackpad: taps, scrolls, swipes, spreads |
| `gestures` | what each two-handed spread does (from `style/gestures.toml`) |
| `holds` | hold keys: Sym for emoji, Q for the next style, W and O yours; their corner colours and legend |
| `rules` | the layout rules every arranged screen keeps, and `check` (see docs/LAYOUT_RULES.md) |
| `glide` | swipe typing: a slide across the letters -> the word it spells, matched on the device against `style/words/en.txt` |
| `protocol` | the wire format: each message as bytes |
| `pairing` | the 6-digit code -> a strong shared key (SPAKE2) |
| `pairlink` | the link in the computer's pairing QR code |
| `channel` | the encrypted link on that key (Noise handshake, sealed frames) |
| `session` | one whole connection, phone side and computer side, in order |
| `privacy` | local-network check, log redaction, what may arrive unencrypted |

## Docs

| file | read it for |
|---|---|
| [`docs/STYLE_GUIDE.md`](docs/STYLE_GUIDE.md) | the look (colours, type, sizes, icon), how it behaves, how we write, and the code rules |
| [`docs/COMPONENTS.md`](docs/COMPONENTS.md) | every on-screen piece: what it is, where it's decided, where it's drawn, how it fits each screen |
| [`docs/LAYOUT_RULES.md`](docs/LAYOUT_RULES.md) | the rules every screen follows (on the glass, clear of the system, once, apart, big enough, keys first; one place for the menu), where each is kept, and the preview tool that draws any case |
| [`docs/FEATURES.md`](docs/FEATURES.md) | what myBoard does, by tier (Free and Pro): ready, in testing and planned; written for the project pages |
| [`docs/MYAI_UI.md`](docs/MYAI_UI.md) | how myBoard fits the myAI UI library: shared tokens, what stays native, overflow and motion |
| [`docs/HOW_IT_STAYS_PRIVATE.md`](docs/HOW_IT_STAYS_PRIVATE.md) | pairing, encryption and the wire format, in plain words |
| [`docs/PRIVACY.md`](docs/PRIVACY.md) | each privacy promise, the code that keeps it and the test that checks it |
| [`docs/DSL.md`](docs/DSL.md) | the board and theme file formats |
| [`docs/APP_REVIEW.md`](docs/APP_REVIEW.md) | the App Store review note: why a keyboard uses the camera, where Pro features are |
| [`docs/REAR_TRACKPAD.md`](docs/REAR_TRACKPAD.md) | the open Duo's back screen as a trackpad, and two-handed gestures |
| [`docs/DEVICE_NOTES.md`](docs/DEVICE_NOTES.md) | what real hardware taught us (read before touching the apps) |
| [`docs/EXTERNAL_DEVICES.md`](docs/EXTERNAL_DEVICES.md) | building a device that receives myBoard (a USB dongle, an ESP32, a Pi): the protocols and the rules |
| [`docs/BRIDGE.md`](docs/BRIDGE.md) | shipping the Mac app, and the prototype's earlier dongle notes |

## How a key press travels

1. A finger lands on the phone. `TouchSurface.swift` hands it to the core's `Keyboard`.
2. The core finds the key under the finger (`layout`) and decides what it means (`input`):
   "key `a` down".
3. `Connection.swift` passes that to the core's `Link`, which seals it (`channel`) into bytes.
4. The bytes cross your local network to the computer.
5. `hosts/macos/src/main.rs` hands them to the core's `HostSession`, which opens the seal and
   checks it came from a paired phone (`session`, `channel`).
6. `plan.rs` turns "key `a` down" into a Mac key code, and `mac.rs` posts it.

## Conventions

- **Pure core, thin shell.** Decisions are functions from values to values, tested as data.
  The code that touches the screen, network or OS only carries out what they return.
- **Small and commented.** Each file starts with what it does and how it fits; written to be
  read by someone new to Rust or Swift.
- **Nothing personal in the repo.** No team IDs (`DEVELOPMENT_TEAM: ""`), secrets, personal
  paths or names in code, docs or screenshots.
- **Before committing:** `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, and update the docs in the same commit.
