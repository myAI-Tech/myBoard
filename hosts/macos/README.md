# myBoard for Mac

The computer side: waits on your local network for your phone, pairs the first time (scan the
QR code, or type the 6-digit code), then types and points for it. A small Rust program on the
shared core. Run it in Terminal, or inside the menu-bar app ([`shells/macos`](../../shells/macos/)).

## Run it

```bash
cargo run -p myboard-mac            # from the repo root
```

It prints whether it **can type**, its address, and (the first time) a **pairing QR code** to
scan with your phone, with the 6-digit code under it. Leave it running; stop it with Ctrl-C.

```bash
cargo run -p myboard-mac -- pair    # show a code to pair another phone
cargo run -p myboard-mac -- forget  # forget every paired phone
```

### Allow it to type

macOS only lets apps post key presses and clicks with the **Accessibility** permission. The
first run asks for it. If it says `Can type: no`, open **System Settings > Privacy & Security >
Accessibility** and turn on the app you run it from (Terminal, iTerm, or Xcode's terminal).
It's checked on every key, so there's no need to restart.

Running from Terminal ties the permission to Terminal, which keeps working across rebuilds.
(A signed app with its own permission comes with the menu-bar version: see
docs/DEVICE_NOTES.md on why ad-hoc signing loses the grant.)

## What's in here

| file | what it does |
|------|--------------|
| `src/main.rs` | the network loop: bytes in, `session` (core) decides, act on what it says |
| `src/plan.rs` | pure: one event from the phone -> what to post on the Mac (tested) |
| `src/store.rs` | the paired phones' keys on disk, readable only by you (tested) |
| `src/mac.rs` | macOS calls: CGEvent posting, the Accessibility check, Bonjour |
| `src/elsewhere.rs` | stand-ins so it builds and tests on Linux and Windows |

## What it does with each event

| from the phone | on the Mac |
|---|---|
| key down / up | the same key, by Mac key code, with its modifiers |
| pointer move | moves the pointer (a drag while a button is held), kept on screen |
| click | left, right or middle; two quick clicks in place are a double click |
| scroll | scrolls by pixels |
| three- or four-finger swipe | Control + arrow: switch Spaces, Mission Control, App Exposé |

## Privacy

It only *posts* events: no event taps, no Input Monitoring, nothing read from the keyboard,
clipboard or screen. It accepts connections from the local network only, acts only on events
sealed by a paired phone, and writes nothing to disk but the paired keys
(`~/Library/Application Support/myBoard/paired-phones`). It never prints what you type.
See [docs/PRIVACY.md](../../docs/PRIVACY.md).
