# Bluetooth mode

**A backup for when there's no Wi-Fi.** Wi-Fi with the myBoard app is the main way to connect: it's
smoother, and Apple allows it. Bluetooth mode is off until you switch it on.

The phone as an ordinary Bluetooth keyboard and mouse. Nothing is installed on the computer and
no Wi-Fi is needed: the computer pairs with the phone from its own Bluetooth settings, and its
built-in driver does the rest.

**Status: Testing.** The reports are tested (`core/src/hid.rs`). Pairing with real computers
hasn't been tried yet: see [What to try](#what-to-try).

## Use it

1. On the phone, open **Computers**, scroll to **No Wi-Fi?**, turn on **Bluetooth keyboard** and pick the kind of
   computer. iOS asks once for permission to use Bluetooth.
2. On the computer, open Bluetooth settings and connect to **myBoard** (it may show your phone's
   name instead).
3. Accept the pairing request on the phone.

**A Mac or iPad on your own Apple Account** may not list the phone, because it already knows it.
Keep its Bluetooth settings open and use **Connect from this phone** in the same sheet.

**Trouble?** Forget the pairing on both the computer and the phone (Settings > Bluetooth), then
pair again. A computer also remembers the report map from pairing, so do the same after an
update that changes `REPORT_MAP`.

## Bluetooth or the Mac app?

| | myBoard app on the computer (Wi-Fi) | Bluetooth mode |
|---|---|---|
| On the computer | the myBoard app and the Accessibility permission | nothing |
| Network | the same Wi-Fi | none |
| Computers | Mac today | anything that takes a Bluetooth keyboard |
| Pointer | every frame | about 15 to 60 moves a second, as the link allows |
| Swipes | the Mac's own actions | the usual shortcut for the kind of computer you picked |
| Encryption | myBoard's own, end to end | Bluetooth's pairing |

## What each platform allows

- **iPhone and iPad.** Apps offer Bluetooth services through Core Bluetooth. It refuses the
  keyboard service's short number (`1812`) but takes the same number written out in full, which
  is what we do. An Apple engineer has said on the developer forums that
  [apps aren't allowed to offer this service](https://developer.apple.com/forums/thread/858265).
  Apps that do it are on the App Store ([Bluetouch](https://apps.apple.com/us/app/bluetouch/id1622635358)
  says it needs no software on the computer), but an iOS update or App Review could stop it.
  So it stays a second way to connect, never the only one.
- **Android** has an official way: [`BluetoothHidDevice`](https://developer.android.com/reference/android/bluetooth/BluetoothHidDevice),
  since Android 9 (API 28), if the phone's maker left it on. There's no Android app yet. When
  there is, it can send the reports from `core/src/hid.rs` as they are.

The full-length number was learned from [Twiddle](https://github.com/jossammil/twiddle) (MIT),
an open-source app that does the same. The code here is our own.

## How it works

`Connection.swift` hands each event to `BluetoothKeyboard.swift` instead of the network link.
The core's `Hid` turns it into a report, and Core Bluetooth sends it.

- **Keys and clicks** go in order and are never dropped or merged.
- **Moves** waiting for the link are added together and paced, so the pointer doesn't trail
  behind your finger when Bluetooth is slow.
- **Scrolling and swipes** depend on the kind of computer. A Mac flips a mouse wheel ("natural
  scrolling", on by default), so it gets the opposite direction. If you turned that off, pick
  Windows.
- **Keys are US positions**, as on any plain keyboard: the computer's own keyboard setting
  decides which letter a key types.
- **Leaving the app or pausing** lets go of every key.

## What to try

On real devices, before calling this Ready:

- [ ] pair with a Mac on another Apple Account, and with your own through Connect from this phone
- [ ] pair with Windows 11 and with Linux (GNOME)
- [ ] an unpaired computer can't listen: declining the pairing request leaves it with nothing
- [ ] turn Bluetooth off and on, lock the phone, walk away and back: it reconnects, no key sticks
- [ ] scrolling direction and each swipe, on each kind of computer
- [ ] swipe typing: a whole word arrives complete and in order

Before a release: get myBoard its own vendor and product number. `BluetoothKeyboard.swift` uses
[pid.codes](https://pid.codes)' shared testing number, which isn't meant for shipped products.
