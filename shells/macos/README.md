# myBoard for Mac (menu-bar app)

A keyboard icon in the menu bar. Click it to see which phone is connected, to pair a new
phone (a QR code to scan, or a 6-digit code to type), and to start myBoard at login.

## Open it in Xcode

```sh
./shells/macos/setup.sh
```

1. Pick the **myBoardMac** scheme, then under *Signing & Capabilities* pick your team (any
   Apple ID works; leave `DEVELOPMENT_TEAM` empty in `project.yml`, never commit it).
2. Press **Run**. There's no window and no Dock icon: a keyboard icon appears in the menu
   bar. Xcode builds the Rust host and puts it inside the app (`build-host.sh`).
3. The first time, macOS asks to allow **myBoard** under *System Settings > Privacy &
   Security > Accessibility*. Turn it on. The panel says "can't type" until you do, and
   notices by itself when you have. (Signed with your team, the permission survives rebuilds;
   an unsigned build loses it every time, see [docs/DEVICE_NOTES.md](../../docs/DEVICE_NOTES.md).)
4. Optional: **Product > Archive > Distribute App > Copy App** gives a `myBoard.app` to keep
   in Applications, so you don't need Xcode open. Then turn on *Start at login* in its panel
   (it only works for an app in Applications, not one run from Xcode's build folder).

Quit the Terminal host (`cargo run -p myboard-mac`) before running the app. Both work, but
two hosts on one Mac advertise the same name and the second gets " (2)" added, which is
confusing when you pair.

## Pair your phone

1. Click the menu-bar icon. With no phone paired yet the QR code shows by itself; otherwise
   click **Pair a new phone…**.
2. On the phone, either scan the QR code with the Camera app (it opens myBoard) or open
   myBoard, tap the status at the top left, and tap **Scan the QR code**. The code and the
   Mac's address are filled in; tap **Pair**.
3. No camera handy: type the 6-digit code under the QR code into the same sheet, pick the Mac
   in *Computers on your network* (or type the address the panel shows), and tap **Pair**.
4. The panel says **Connected to** your phone, and the code stops working. Five wrong codes
   replace it with a new one.

From then on the phone connects by itself whenever both are on the same network.
**Forget paired phones…** in the panel removes every phone (each pairs again with a new
code).

## If something's off

| what you see | what to do |
|---|---|
| "can't type" in the panel | allow **myBoard** in *Privacy & Security > Accessibility*; if it's already on, remove it with − and run again (the build changed) |
| the phone says "Looking…" forever | same Wi-Fi on both? Some networks block Bonjour: type the address the panel shows |
| the phone says Local Network is off | iPhone *Settings > Privacy & Security > Local Network > myBoard* |
| "The host stopped." | click **Start again**; if it keeps stopping, run `cargo run -p myboard-mac` in Terminal to see why |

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
