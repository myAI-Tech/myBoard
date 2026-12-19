# myBoard for Mac (menu-bar app)

A keyboard icon in the menu bar. Click it to see which phone is connected, to pair a new
phone (a QR code to scan, or a 6-digit code to type), and to start myBoard at login.

## Install it (and update it)

```sh
./shells/macos/install.sh
```

Builds the app with the Rust host inside, puts it in **Applications** (replacing the copy
there), and starts it. Run it again after every update: it quits the running copy and any
Terminal host first. This is the everyday way to run myBoard on your Mac, with the
menu-bar icon, the app icon, Launchpad and Spotlight, and *Start at login*.

The first time, it needs your signing team: open the project once with `setup.sh` (below)
and pick your team, or run `MYBOARD_TEAM=<your Team ID> ./shells/macos/install.sh`. It's
remembered in `shells/.team`, which git ignores (`shells/team.sh`), and both apps use it.
`shells/ios/setup.sh` runs this script first, so building the phone app installs the Mac
app too. Signed with the same team, macOS keeps
the Accessibility permission across updates.

Only keep one myBoard: the one in Applications. If an older copy shows up in Launchpad or in
*Privacy & Security > Accessibility* (one Xcode ran from its build folder, or an earlier
archive), quit it, remove it from Accessibility with −, and delete it.

## Open it in Xcode (to work on it)

```sh
./shells/macos/setup.sh
```

1. Pick the **myBoardMac** scheme. Your team is already set if `install.sh` or the iOS
   `setup.sh` has found it; otherwise pick it under *Signing & Capabilities* (any Apple ID
   works). It's never written into `project.yml`.
2. Press **Run**. There's no window and no Dock icon: a keyboard icon appears in the menu
   bar. Xcode builds the Rust host and puts it inside the app (`build-host.sh`).
3. The first time, macOS asks to allow **myBoard** under *System Settings > Privacy &
   Security > Accessibility*. Turn it on. The panel says "can't type" until you do, and
   notices by itself when you have. (Signed with your team, the permission survives rebuilds;
   an unsigned build loses it every time, see [docs/DEVICE_NOTES.md](../../docs/DEVICE_NOTES.md).)
4. To keep it without Xcode, use `install.sh` (above) rather than running from Xcode: a copy
   run from Xcode's build folder is a second app, and *Start at login* doesn't work for it.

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
| `install.sh` | builds the app and installs it in Applications; run after each update |
| `setup.sh` | generates the project and opens Xcode |
| `build-host.sh` | builds the Rust host (`hosts/macos`) and copies it into the app; Xcode runs it on every build |
| `App/MyBoardMacApp.swift` | the menu-bar icon and its panel: status, QR code, start at login |
| `App/Host.swift` | runs the host inside the app (`myboard-mac --app`) and reads its notes |

The app is only a window onto the Rust host: pairing, encryption and typing all happen there.
The host's notes to the app (`hosts/macos/src/notes.rs`) can't carry anything typed.
