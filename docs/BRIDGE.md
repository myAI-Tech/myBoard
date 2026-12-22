# myBoard bridge: protocol for a USB dongle

> **Carried over from the Duo Keys prototype** (Unfold Adventures `Docs/DUOKEYS_BRIDGE.md` at commit `8cd1ab2`),
> renamed for myBoard. Code paths and identifiers below (`Shared/DuoKeys/...`, `DuoKeysServer`,
> `_dukeys._tcp`) name the Swift prototype, now in `prototype/swift/`. As the Rust core and new apps
> take each piece over, update the row to point at the new code, in the same commit.

> **Superseded for devices:** [EXTERNAL_DEVICES.md](EXTERNAL_DEVICES.md) now describes how a
> device receives myBoard, with myBoard's own pairing and encryption on every link. The BLE
> layout below is the prototype's, kept for reference.

**Status: a specification only. No firmware exists yet.** The phone side has the format
(`BridgeReport` in `Sources/DuoKeys/InputTransport.swift`). `BLEBridgeTransport` is still a
stub.

## Why a dongle

The aim is no software on the computer: pair the phone and it works as a keyboard and
trackpad on a Mac, Windows or Linux machine.

When this was written we thought iOS couldn't do that alone. It can, in a way Apple doesn't
promise to keep: see [BLUETOOTH.md](BLUETOOTH.md). The routes below don't depend on that:
something on the computer's side translates. There are two choices:

| Route | Computer needs | Works on |
| --- | --- | --- |
| Helper app (today: `DuoKeys Mac`) | Our app, plus the Accessibility permission | Mac now. Windows and Linux need their own helpers (`SendInput`, `uinput`). |
| **USB bridge dongle** | Nothing: it is an ordinary USB keyboard and mouse | Any computer with USB, including BIOS screens and login windows |

The dongle is a small board with Bluetooth LE and native USB, for example:

- an ESP32-S3 (TinyUSB);
- an nRF52840 (a USB dongle-sized board, or Adafruit's Feather or ItsyBitsy);
- a Raspberry Pi Pico W / 2 W.

The phone talks to it over a custom BLE GATT service. It forwards what it receives as USB
HID reports.

## Shipping the Mac helper (the route chosen for now)

The `DuoKeys Mac` target ships two ways from one code path. Only the entitlements file differs,
picked with the build setting `DUOKEYS_CHANNEL`:

- **`AppStore`** (default): `DuoKeysMac-AppStore.entitlements`. App Sandbox on, plus
  `network.server` (listen for the phone) and `network.client`.
- **`Direct`**: `DuoKeysMac-Direct.entitlements`. Sandbox off, same network keys, for a
  notarized download (Developer ID, hardened runtime).

It asks only to **post** events (`CGPreflightPostEventAccess` / `CGRequestPostEventAccess`,
listed under Privacy & Security › Accessibility). It never reads other apps' input, so it
needs no Input Monitoring. macOS has no Info.plist usage string for this permission, so the
explanation lives in the app's menu, which links to the settings pane when access is denied.

**App Review risk.** Sandboxed apps that post keyboard and mouse events to other apps have
been rejected before, under guideline 2.4.5 (Mac apps must be self-contained and not take
control of other apps). Similar remote-control apps are on the store, but approval isn't
guaranteed. If it is declined, the fallback is the notarized direct download:
`DUOKEYS_CHANNEL=Direct`, signed with Developer ID and notarized.

## GATT service

| Item | UUID | Properties | Notes |
| --- | --- | --- | --- |
| Service "myBoard Bridge" | `6D4B0001-8F3C-4E7A-9C1B-2D5E7F8A9B0C` | Primary | Advertised in the scan response, with the local name `myBoard-XXXX` (the last 4 hex digits of the MAC address). |
| Input | `6D4B0002-8F3C-4E7A-9C1B-2D5E7F8A9B0C` | Write Without Response | One or more reports per write (see below). Only accepted once the link is encrypted. |
| Status | `6D4B0003-8F3C-4E7A-9C1B-2D5E7F8A9B0C` | Read, Notify | 1 byte of flags. bit0: the USB host is connected. bit1: the host's Caps Lock LED is on. bit2: input is paused (button on the dongle). |
| Info | `6D4B0004-8F3C-4E7A-9C1B-2D5E7F8A9B0C` | Read | Text: the firmware version and the protocol version, `"1.0.0;p1"`. |

**Security.** The dongle requires LE Secure Connections bonding, with passkey entry. The
dongle shows or blinks a 6-digit passkey, or it has a fixed one printed on it. It ignores
writes from a connection that isn't bonded and encrypted, so a nearby phone that isn't
paired can't type into the computer. It bonds to one phone at a time, and holding its button
for 3 seconds clears the bond.

**Timing.** Request a connection interval of 7.5–15 ms. The phone sends pointer motion once
per display frame, already coalesced (added up per frame), the same as the network
transport.

## Reports (the Input characteristic)

Each report is a 1-byte type and fixed little-endian fields. A write may hold several
reports back to back, up to the negotiated MTU. The dongle processes them in order.

| Type | Bytes | Fields |
| --- | --- | --- |
| `0x01` key down | 3 | HID usage (page 0x07, low byte), modifiers |
| `0x02` key up | 3 | HID usage, modifiers |
| `0x03` pointer move | 5 | dx int16, dy int16 (points; +y down) |
| `0x04` button | 3 | button (0 left, 1 right), down (1 or 0) |
| `0x05` scroll | 5 | dx int16, dy int16 (points; the dongle scales them to wheel steps) |
| `0x06` ping | 1 | none |

The modifiers byte is `1` Control, `2` Shift, `4` Option/Alt, `8` Command/GUI. It is the same
byte the network protocol uses. The usages are the standard USB "Keyboard/Keypad" page:
letters `0x04–0x1D`, digits `0x1E–0x27`, Enter `0x28`, Esc `0x29`, Backspace `0x2A`, Tab
`0x2B`, Space `0x2C`, punctuation `0x2D–0x38`, arrows `0x4F–0x52`, and left
Ctrl/Shift/Alt/GUI `0xE0–0xE3` plus right Alt `0xE6`. They are listed in
`Shared/DuoKeys/Keys.swift`.

## What the dongle does with them

- **Keys.** It keeps a 6-key-rollover boot keyboard report: the modifier bitmap built from
  the key-down and key-up events of `0xE0–0xE7`, plus up to 6 held usages. It sends the
  report on every change and releases everything if the BLE link drops.
- **Mouse.** A relative mouse report with buttons, X, Y and wheel. It splits large deltas
  into steps of ±127, adds scroll up into wheel steps (about 1 step per 20 points), and
  sends horizontal scroll as AC Pan.
- **Ping.** If nothing (not even a ping) arrives for 3 s, it releases all keys and buttons.
- **Caps Lock.** It reflects the host's Caps Lock LED (the HID output report) in Status
  bit1, so the phone's Shift lamp can match.

## What's left

- **Phone.** Fill in `BLEBridgeTransport`: scan for the service, connect, bond, write
  `BridgeReport.encode` frames, and watch Status. Add `NSBluetoothAlwaysUsageDescription`.
- **Firmware.** Pick a board, then use TinyUSB HID (keyboard plus mouse composite) and the
  vendor's BLE stack. The spec above is the whole contract between them.
