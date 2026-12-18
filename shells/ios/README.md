# myBoard for iPhone and iPad

A thin SwiftUI app over the Rust core. The core lays out the keys, reads every touch, pairs
and encrypts; this app draws, listens to fingers and moves bytes over the network.

## Run it

You need a Mac with Xcode, [Homebrew](https://brew.sh), and Rust installed with **rustup**
(Homebrew's plain `rust` formula can't build for iOS).

```bash
brew install rustup xcodegen
# Homebrew keeps rustup out of the PATH (it clashes with its plain `rust`); put it first:
echo 'export PATH="/opt/homebrew/opt/rustup/bin:$PATH"' >> ~/.zshrc && source ~/.zshrc
rustup default stable     # once: installs the stable toolchain
./shells/ios/setup.sh     # from the repo root
```

`which cargo` should now print `/opt/homebrew/opt/rustup/bin/cargo`. (`setup.sh` and the Xcode
build step find rustup there by themselves, even without the PATH line.)

`setup.sh` adds the iOS targets to Rust, builds the core, generates `myBoard.xcodeproj` from
`project.yml` and opens it. Then in Xcode:

1. Pick the **myBoard** scheme and your iPhone (or an iOS Simulator) at the top.
2. Select the **myBoard** target > **Signing & Capabilities** > choose your **Team**. (This
   stays on your Mac: the project file isn't committed, and `project.yml` keeps
   `DEVELOPMENT_TEAM` empty on purpose.)
3. Press **Run** (⌘R).

On the Mac, start the other side with `cargo run -p myboard-mac` (see
[hosts/macos/README.md](../../hosts/macos/README.md)). It prints a 6-digit code; tap the
status at the top left of the phone, pick the Mac and type the code. After that the phone
reconnects by itself.

The Simulator can't reach a Mac's Bonjour reliably and has no multi-finger touch, so use a
real phone for typing and pointing.

### When you change things

- **Swift files** (`App/`): just build in Xcode.
- **Rust** (`core/`, `ffi/`): just build in Xcode. A build step runs `build-core.sh` first,
  which rebuilds the core and regenerates its Swift API.
- **`project.yml`** (or after adding a Swift file): run `xcodegen generate` in `shells/ios`.

## What's in here

| file | what it does |
|------|--------------|
| `project.yml` | the Xcode project, as text (XcodeGen). Info.plist keys live here too |
| `setup.sh` | one-step setup: tools, core, project, open Xcode |
| `build-core.sh` | builds the Rust core for iOS and writes its Swift API into `Generated/` |
| `App/MyBoardApp.swift` | the entry point, and a map of the other files |
| `App/KeyboardScreen.swift` | draws the all-glass board (keys set in wells), the top bar and the pairing sheet button |
| `App/Positions.swift` | A computer for each position: in the "…" menu, pick the computer for how you're holding it now (open, closed, upright, sideways, flipped); turning into that position switches to it |
| `App/Arrange.swift` | **Arrange** mode: pick Bridge, Split, One hand or Full screen under Shape, then drag to move, pinch to resize, Split / Join, Thumb arc (each half bent round your thumb), Stick (show, hide, or drag the pointing stick anywhere), trackpad areas, and a chip on each spot of free glass to fill it with a trackpad, Touch Bar or gesture keys; saved per posture. Or from the keys: hold G+H and pull apart (wider), hold 1+0 and drag up or down (taller keys). Upright and sideways keep separate arrangements |
| `App/TouchSurface.swift` | a multi-touch view that hands every finger to the core |
| `App/KeyboardModel.swift` | holds the core's `Keyboard`; touch -> core -> events -> connection |
| `App/Connection.swift` | Bonjour and the socket; hands bytes to the core's `Link` |
| `App/PairSheet.swift` | pair (scan the QR code or type the code), and switch between paired computers |
| `App/Scanner.swift` | scans the computer's pairing QR code (VisionKit, on the phone) |
| `App/Device.swift` | posture (which board), screen density, this phone's addresses |
| `App/Keychain.swift` | keeps each computer's paired key, on this device only |
| `App/Shared.swift` | what the widgets share with the app (an App Group): computer names and the default, never keys |
| `Widgets/Widgets.swift` | the Home Screen widgets (own target): the computer switcher, and a trackpad button |
| `App/BackPad.swift` | the back trackpad: the practice pad and the outer-screen routing |
| `App/BackCamera.swift` | the camera the outer screen needs, its always-visible preview badge |
| `Generated/` | written by `build-core.sh`; never committed |

The Swift API (`Keyboard`, `Link`, `Event`, ...) is documented in `ffi/src/` in the repo root.

## Widgets

Two Home Screen widgets come with the app (the **MyBoardWidgets** target): **Computers**, to
pick which paired computer myBoard connects to, and **Trackpad**, which opens myBoard as a
trackpad for that computer. In Xcode, set your team on both targets; automatic signing then
registers the App Group (`group.org.myai.myboard`) they share.

## Not done yet

- **The rear trackpad on the real back screen** still needs trying on a Duo: iOS reaches the
  outer screen only through a camera accessory, so the back trackpad turns the camera on, with
  its preview always in sight (`BackCamera.swift`,
  [docs/REAR_TRACKPAD.md](../../docs/REAR_TRACKPAD.md)).
- Settings (pointer speed, acceleration), the key pop-up preview, the one-handed dock, the
  orientation lock and an app icon: all in the prototype (`prototype/swift/`), to port next.
