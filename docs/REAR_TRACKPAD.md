# The rear trackpad (Duo open, held like a handheld console)

With the Duo opened, its outer screen faces away from you. myBoard can use that back screen as
the trackpad, like the rear touch pad of a handheld console: your index and middle fingers
point and scroll from behind while both thumbs type on a big keyboard across the front.

```
   front (facing you)                    back (facing away)
 +-----------+-----------+            +-----------------------+
 | esc 1 2 . | 6 7 8 9 . |            |                       |
 | tab q w . | y u i o . |            |   trackpad: index and |
 | sym a s . | h j k l . |            |   middle fingers      |
 | shift z . | b n m , . |            |                       |
 | ctrl alt  | space  <> |            +-----------------------+
 +-----------+-----------+              (seen from behind)
       thumbs type
```

## What's in the core (done, tested)

| piece | where | what it does |
|-------|-------|--------------|
| Rear trackpad reducer | `core/src/rearpad.rs` | touches on the back screen in, messages out: taps, pointer, scroll, swipes, tap-and-drag, grip and resting-finger rejection, mirroring |
| `Swipe` frame | `core/src/protocol.rs` | kind `0x0C`: fingers (2 to 5) and a direction; sealed like every other event |
| `duo-thumbs` board | `style/boards/duo-thumbs.toml` | the `split` rows with no front trackpad, so keys grow (11.2 mm vs 9.8 mm on the 860 x 420 pt snapshot) |
| `duo-thumbs` posture | `style/boards/index.toml` | which board the app shows in this mode |
| Two-handed spread and pinch | `core/src/rearpad.rs` | both hands moving apart or together on the back: a `Spread` that stays on the phone |
| Spread slots | `style/gestures.toml`, `core/src/gestures.rs` | what each spread does: switch layer, cycle layers, or press a hotkey |
| Layer events | `core/src/input.rs` | `ChooseLayer` / `NextLayer` for the keyboard, and `thumbs_off_keys` for the thumb modifiers |

## Gestures

| fingers | tap           | drag |
|---------|---------------|------|
| 1       | left click    | move the pointer |
| 1       | tap, then tap and drag within 0.35 s | hold the left button while moving (select text, move windows) |
| 2       | right click   | scroll (natural: content follows the fingers) |
| 3       | middle click  | one swipe: left, right, up or down |
| 4, 5    | nothing       | one swipe with that many fingers |

| 2 + 2, 3 + 3 | nothing | both hands apart (spread) or together (pinch): a slot from `style/gestures.toml` |

- A tap is every finger down and up within 0.25 s, none moving more than 6 pt. It counts the
  most fingers down at once, so a slightly staggered two-finger tap is still a right click.
- A swipe fires once, when the fingers' average travel passes 40 pt, in the direction it went
  furthest. Then nothing more happens until every finger lifts.
- Tap-and-drag sends a click first (from the tap), then holds the button. That reads as "click,
  then press and drag" on every OS, which is what selecting text needs anyway.
- Two-finger swipes are scrolling. A separate "two-finger flick = Back/Forward" would fight with
  sideways scrolling, so it's left out until someone misses it.

## Spreads and pinches: switching layers and hotkeys with both hands

Put two fingers of each hand on the back and move the hands **apart**, from the middle out
towards the edges (a spread, `out-`), or **together**, from the edges in towards the middle (a
pinch, `in-`). Three fingers per hand is another gesture each way. Holding thumbs on the front
picks the slot: none, left, right or both. That's 16 slots:

| slot | hands | fingers per hand | thumbs held on the front | shipped default |
|------|-------|------------------|--------------------------|-----------------|
| `out-2` | apart | 2 | none | `next-layer` (letters, symbols, numbers, letters...) |
| `out-2+left` | apart | 2 | left | `sym` |
| `out-2+right` | apart | 2 | right | `num` |
| `out-2+both` | apart | 2 | both | (nothing) |
| `out-3`, `out-3+left`, ... | apart | 3 | as above | (nothing) |
| `in-2` | together | 2 | none | `letters`: back to the keyboard from any layer |
| `in-2+left`, `+right`, `+both` | together | 2 | as above | (nothing) |
| `in-3` | together | 3 | none | `keys:cmd+space` (Spotlight; Start search on Windows) |
| `in-3+left`, `+right`, `+both` | together | 3 | as above | (nothing) |

Each slot is one line in `style/gestures.toml`: `next-layer`, `letters`, `sym`, `num`, or
`keys:<modifiers>+<key>` for a hotkey. Unknown slots, actions and key names are errors.

**Getting back.** However a layer was reached (any finger count, any thumbs), a two-finger
pinch with no thumbs (`in-2`) returns to the letters. Hotkeys don't need undoing: they press
and release at once, so there's nothing to revert.

**The animation (for the app).** When a spread or pinch changes the layer, the keyboard's two
halves slide in from the outer edges and meet in the middle, showing the new layer's legends as
they land. It mirrors what the hands just did and confirms the change without looking down at
a label. A hotkey slot doesn't animate the board; a short haptic tick is enough. This is the
app's to draw: the core only says which layer is now showing (`InputState::layer`).

- A spread or pinch fires once, when each hand has moved 20 pt. Four fingers all moving the same
  way are still a four-finger swipe, and a spread is never sent to the host as a gesture: the
  phone acts on it (a hotkey goes over as ordinary sealed key presses).
- **Thumbs count only when they're off the keys** (the margins round the board, or the
  hinge). A thumb resting on a key would already have typed that key, so it can't double as a
  modifier.
- An **international** layer (accented letters, other alphabets) needs more than a new slot:
  the wire only carries US key codes today, so typing `é` needs either a text frame the host
  types as Unicode, or the host's own keyboard layout. That's a separate piece of work.
- Macros (a sequence of keys) were out of scope in the plan; a slot holds one hotkey.

All the numbers come from the theme's `[feel]` (shared with the front trackpad) plus
`RearConfig` (`rest_time` 0.5 s, `swipe_distance` 40 pt, grip margin). Expect to tune them on the
device.

## Holding the device

- **Grip margin.** Touches that start within the margin of the back screen's edges are ignored
  until they lift: that's where fingers wrap round to hold the phone.
- **Resting fingers.** A finger that sits still for 0.5 s before anything is decided becomes
  *resting*: it doesn't count toward the finger total, moves nothing and clicks nothing. It
  rejoins once it travels past the drag threshold. So a ring finger holding the back doesn't
  turn a one-finger tap into a right click.
- **Mirroring.** Seen from the front the back screen is mirrored. `mirror_x` (on by default)
  flips sideways motion so the pointer follows your hand. Whether `mirror_y` is needed too, and
  whether the back screen reports landscape or portrait coordinates when open, is
  **unconfirmed** until tried on the device.

## What each host does with a swipe

The phone says only "three fingers, left"; the host agent picks the action, because only it
knows the OS. Proposed defaults, chosen to match each OS's own trackpad:

| swipe | macOS | Windows | Linux (GNOME) |
|-------|-------|---------|---------------|
| 3 left / right | next / previous Space (Ctrl+Right / Ctrl+Left) | switch app (Alt+Tab / Alt+Shift+Tab) | next / previous workspace (Super+PageDown / Super+PageUp) |
| 3 up | Mission Control (Ctrl+Up) | Task View (Win+Tab) | Activities (Super) |
| 3 down | App Exposé (Ctrl+Down) | Show desktop (Win+D) | Activities (Super) |
| 4 left / right | as 3 | next / previous desktop (Ctrl+Win+Right / Left) | as 3 |
| 4 up / down | as 3 | as 3 | as 3 |

These live in the host agents (not built yet). Each should be changeable in the host's menu.

## Where the app is (December 2026)

- **Practice pad: works.** On the phone, top bar > **Back trackpad** opens a full-screen pad on
  the front that feeds the same reducer, unmirrored: point, click, scroll, swipe and two-handed
  spreads can all be tried and tuned there.
- **The real back screen: only through the camera.** iOS 27.1 lends apps the outer screen
  while the Duo is open only through `CameraCaptureAccessory`, which needs the app's camera
  running with a live preview (Apple, developer forums: "the only way to use both inner and
  outer displays at the same time"; touches on it work). Without it, iOS offers no extra
  scene: the first device test registered nothing. So the test screen has a switch, *Use the
  outer screen (turns the camera on)*: a small live preview sits in the top bar and the outer
  screen becomes the trackpad (`shells/ios/App/BackCamera.swift`). This is an experiment: the
  camera light stays on, and App Review may ask why a keyboard runs the camera.

## What has to wait for the apps

These can't be checked from the core; they're the first things to try on the device:

1. **Does the phone's OS deliver touches on the outer screen while the Duo is open?** This
   decides whether the mode is possible at all. The outer screen may show up as a second
   screen or scene the app can claim, or be switched off when the hinge opens. The prototype
   never tried it. If it isn't possible,
   the core pieces still work for a phone-plus-tablet setup but this mode is shelved.
2. How the back screen's coordinates turn when open (decides `mirror_x` / `mirror_y`).
3. The grip margin in millimetres, and whether the default rest time feels right.
4. Whether the `duo-thumbs` board should sit lower on the front (nearer the thumbs) rather than
   centred: the DSL can't anchor a board to the bottom yet.
5. Where thumbs rest off the keys on the `duo-thumbs` board, and whether that's comfortable
   while the other fingers spread on the back.
6. A way into the mode: a top-bar toggle on the open Duo (`duo-open` to `duo-thumbs` and back).

## Privacy

Nothing new leaves the phone: swipes are one more sealed event. `privacy::redact` logs a swipe
as just `"swipe"` and a swipe arriving in the clear is dropped; both are tested
(`core/src/privacy.rs`).
