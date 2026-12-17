# External devices

How to build something that receives myBoard: a USB dongle, a board you already own, a Wi-Fi
relay, a Raspberry Pi. It describes the **protocols** a device can support and what each one
asks of it. The exact bytes are in [`core/src/protocol.rs`](../core/src/protocol.rs); you
shouldn't need them if you reuse the core.

**Status (December 2026):** a draft. The Mac host speaks the Network protocol below, and the
phone app connects to anything that does. Nothing else here is built yet.

## The idea

The phone is the keyboard and trackpad. A **receiver** turns what it sends into typing and
pointing on a **computer**. Today the only receiver is the Mac host app. An external device
is a receiver that lives outside the computer and plugs into it as ordinary hardware, so
the computer needs no software and it works anywhere a USB keyboard does: Mac, Windows,
Linux, an iPad, the login screen, even firmware setup screens.

```text
phone ── link protocol ──▶ device ── output protocol ──▶ computer
         (Network or BLE)            (USB HID, or Bluetooth HID)
```

A device picks **one link protocol** to hear the phone and **one output protocol** to talk to
the computer. Every device, whatever it picks, keeps the [rules](#rules-every-device-keeps).

## Link protocols: phone to device

### Network (works today)

The device joins the same Wi-Fi as the phone and behaves exactly like the Mac host.

- **Find:** announce `_myboard._tcp` on Bonjour/mDNS (`local.` only). Port 47800 is the
  default. The phone also takes a typed address (`192.168.1.20:47800`) when Bonjour is blocked.
- **Pair:** the device shows a 6-digit code; the phone and device turn it into a shared key
  (SPAKE2) and both keep it. See [Pairing without a screen](#pairing-without-a-screen).
- **Connect:** every connection opens an encrypted channel on that key (Noise `NNpsk0`).
  Everything typed or pointed arrives sealed inside it.
- **Keep alive:** the phone pings once a second and the device echoes each ping. Silence for
  10 seconds ends the connection.

[HOW_IT_STAYS_PRIVATE.md](HOW_IT_STAYS_PRIVATE.md) explains pairing and the channel in plain
words. Good fit: an ESP32 or ESP32-S3, a Raspberry Pi, anything with Wi-Fi.

### Bluetooth LE (planned)

The same conversation as Network (the same pairing, the same encrypted channel, the same
events), carried over a Bluetooth LE GATT service instead of a socket. For devices without
Wi-Fi, and for when there's no shared network. The phone app doesn't speak it yet; the GATT
service will be specified here when it does. Until then, [BRIDGE.md](BRIDGE.md) has the
prototype's earlier BLE layout, which relied on Bluetooth bonding alone and is superseded:
myBoard's own pairing and encryption run on top of whichever link is used.

Good fit: an nRF52840, an ESP32-S3, a Raspberry Pi Pico W / 2 W.

## What arrives: the events

Whatever the link, the device receives the same small set of events, in order:

| Event | Means | A device should |
|---|---|---|
| **Name** | the phone's name, first thing after connecting | show it if it can ("Connected to ...") |
| **Key** down / up | a USB HID usage (keyboard page 0x07) and the modifiers held | press or release that usage |
| **Pointer** | move by (dx, dy) points, +y down | move the mouse, in steps it can send |
| **Button** down / up | left, right or middle | press or release it |
| **Scroll** | (dx, dy) points, natural direction | turn into wheel and pan steps (about 1 per 20 points) |
| **Swipe** | 2 to 5 fingers, left, right, up or down | send that computer's hotkey for it (on a Mac, Control + arrow) or ignore it |
| **Ping** | still here | echo it |

Keys already arrive as USB HID usages, so a USB device forwards them almost unchanged. A device
that doesn't know an event skips it: new events are added without breaking old devices.

## Output protocols: device to computer

### USB HID (recommended)

Present as a composite USB device: a **boot keyboard** and a **relative mouse** with a wheel
and horizontal pan.

- **Keyboard:** keep the modifier byte and up to 6 held usages (6-key rollover); send a
  report on every change.
- **Mouse:** buttons, X, Y, wheel, pan. Split large moves into steps of ±127.
- **Caps Lock:** read the computer's LED report, so the phone's Shift lamp can match (a
  later event will carry it back).
- **Wake:** ask for USB remote wakeup, so a key press wakes a sleeping computer, as a real
  keyboard does.

Good fit: anything with native USB (ESP32-S2/S3, RP2040, nRF52840, a Pi Zero in gadget mode).

### Bluetooth HID

The device pairs with the computer as a Bluetooth keyboard and mouse (HID over GATT, or
classic HID on an original ESP32). Same reports as USB, no cable, but the computer must be
awake with Bluetooth on to accept it.

## Rules every device keeps

These are myBoard's privacy promises ([PRIVACY.md](PRIVACY.md)). A device that breaks one
isn't a myBoard device.

1. **Only paired phones type.** No events before pairing and the encrypted channel; anything
   that arrives unsealed is dropped. A message that fails to open ends the connection.
2. **Nothing typed is kept or logged.** No key, position or text goes to flash, serial logs or
   anywhere else. Log an event by its kind ("key"), never its contents.
3. **Local only.** No cloud, server, account or analytics. A Network device refuses
   connections from outside the local network.
4. **Let go when the link drops.** Release every key and button the moment the connection
   ends or goes silent, so nothing stays held down on the computer.
5. **Keep keys safe.** Store paired keys where they can't be read back out (encrypted flash or
   a secure element where the board has one), and give a way to forget them all (a button
   held for a few seconds).

## Pairing without a screen

The device must show a 6-digit code once, at pairing. Any of these works; pick what the
hardware has:

- **A small display** shows it (best).
- **A serial console:** plug it in and read the code from a terminal.
- **Blinks:** an LED blinks each digit (zero as one long blink). Slow, but needs nothing.
- **Typed for you:** when plugged into the computer, the device types the code into whatever
  text field is open, then you type it on the phone.

Codes are one-time: a new one after every pairing, and after 5 wrong tries. Pairing should only
be possible after a deliberate action on the device (a button press opens a two-minute
window), so a stranger nearby can't start pairing.

## Building one

**Reuse the core.** `myboard-core` (`core/`) is plain Rust with no operating system calls; it
holds pairing, the channel and the event format, all tested. On a board that runs Rust with
the standard library (ESP32 family with `esp-idf`, any Linux board) a device is mostly
glue: a socket or GATT service in, `HostSession` (`core/src/session.rs`) in the middle, HID
reports out. `hosts/macos/` is a complete receiver to copy from. (Not yet tried on an ESP32;
the crates it uses are pure Rust and should build there.)

**Another language** means matching the core exactly, including the specific SPAKE2 and
Noise setup it uses. `core/tests/protocol.rs` pins the event bytes; matching test values for
pairing and the handshake are still to be published, and are the first thing an
implementation in another language needs.

**Say what you are.** A device should announce what it supports (link, output, firmware
version), so the phone can show it properly. For Network devices this will be a Bonjour TXT
record; the fields are still to be decided, with the first device that needs them.

## Open questions

- The BLE GATT service and how the phone app finds and connects to it.
- Test values for pairing and the handshake, for implementations in other languages.
- An event back from the device to the phone (Caps Lock, "USB not connected").
- Whether a device can hold more than one computer (several USB ports, or switching).
