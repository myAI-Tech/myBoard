# myBoard for Mac (menu-bar app)

A keyboard icon in the menu bar. Click it to see which phone is connected, to pair a new
phone (a QR code to scan, or a 6-digit code to type), and to start myBoard at login.

## Open it in Xcode

```sh
./shells/macos/setup.sh
```

Then pick the **myBoardMac** scheme, set your team under *Signing & Capabilities*, and press
Run. The first time the phone types, macOS asks to allow **myBoard** under *Privacy &
Security > Accessibility*.

You can still run the host without the app: `cargo run -p myboard-mac` (it prints the QR code
in Terminal).

## What's in here

| file | what it does |
|------|--------------|
| `project.yml` | the Xcode project, as text (XcodeGen) |
| `setup.sh` | generates the project and opens Xcode |
| `build-host.sh` | builds the Rust host (`hosts/macos`) and copies it into the app; Xcode runs it on every build |
| `App/MyBoardMacApp.swift` | the menu-bar icon and its panel: status, QR code, start at login |
| `App/Host.swift` | runs the host inside the app (`myboard-mac --app`) and reads its notes |

The app is only a window onto the Rust host: pairing, encryption and typing all happen there.
The host's notes to the app (`hosts/macos/src/notes.rs`) can't carry anything typed.
