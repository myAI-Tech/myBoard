# Style guide

How myBoard looks, how it's written, and how its code is put together. Read this before
changing the apps or the core. For what each on-screen piece is, see
[COMPONENTS.md](COMPONENTS.md); for where files live, [INDEX.md](../INDEX.md).

## 1. The look

**One dark sheet of glass with keys set into it.** No plates, frames or chrome around the keys:
each key sits in its own shallow well, and everything else on screen (trackpad areas, button
strips, the top bar) is the same glass, slightly lighter.

### Colours

Every colour the apps draw comes from the theme ([`style/themes/default.toml`](../style/themes/default.toml)),
by name. Apps ask for a token, never a raw colour, except the app tint (below), which must match `accent`.

| token | value | used for |
|---|---|---|
| `background` | `#060709` | the glass |
| `base` | `#000000` | the well each key sits in |
| `cap` | `#1c1c1f` | a key |
| `cap_pressed` | `#404045` | a key while held |
| `legend` | `#dbdbe0` | letters and labels on keys |
| `bar` | `#0f0f0f` | the top bar |
| `accent` | `#e9452a` | the icon's orange: calls to action, held handle keys, the Arrange outline, switches and checkmarks (`.tint` in `MyBoardApp.swift`) |
| `ok` | `#30d158` | connected |
| `waiting` | `#ff9f0a` | not connected |
| `paused` | `#ffd60a` | typing paused |

The brand palette, from the app icon ([`shells/icon/make-icons.py`](../shells/icon/make-icons.py)):

| name | value | where |
|---|---|---|
| orange | `#E9452A` | the mark, the accent |
| dark | `#23282E` | dark icon background |
| navy | `#303440` | the Navy and Ember alternate icons |
| light | `#EDEEF2` | light icon background |

Rules:
- **Orange means "you can act on this" or "this is held".** Never decoration, never a status.
- **Green, amber and yellow are status only** (connected, waiting, paused), and only on the
  status dot.
- Anything that isn't in use dims to `dimmed_layer` (30%) rather than disappearing, so the
  board never jumps.

### Type

- **The system font (SF Pro) everywhere**, as the keys use. No custom fonts in the apps.
- Key legends are sized by the key, not in points: single characters at `legend_size` (0.34
  of the key pitch), words such as "return" at `label_size` (0.20). Change the size of the
  keys and the type follows.
- Button strips (Touch Bar, gesture keys) use the same small label size; gesture buttons
  show an SF Symbol over a one-word label ("Mission", "Desk ▶").
- Words on keys are lowercase ("return", "tab", "control"), as on a Mac keyboard.

### Shape and spacing

All sizes are in key pitches (one key's width), so every board scales as one:

| what | size |
|---|---|
| gap between keys | 0.10 |
| key corner radius | 0.12 |
| glass between keys and a trackpad area | 0.25 (`TRACKPAD_MARGIN`): a tap that just misses a key still types it |
| button strip depth | 1.25 (`STRIP`) |
| smallest button | 0.55 of a key either way (`SMALLEST`) |
| gap between buttons | 0.12 |

The top bar is 54 pt high, with 40 pt buttons, 12 pt padding and 8 pt between items
(`[bar]` in the theme).

### The icon

The smiling "my" keyboard: hand-lettered "my" whose y runs on into a key cap with a face
(eyes, a pointer for a nose, a smile). Light mode is orange on light grey, dark mode orange
on dark, tinted white; four other colourways are alternates in the app's menu. The outline is
traced from the original drawing (`shells/icon/mark.svg`); redraw it there, then run
`python3 shells/icon/make-icons.py`.

## 2. How it behaves

- **Nothing moves under a finger.** Layout changes happen when no key is held: arranging,
  turning the device, folding.
- **Every gesture has a plain way too.** G+H, 1+0 and hold-for-trackpad are shortcuts; the
  same changes are in Arrange and the menu.
- **Holding turns keys into trackpad.** The space bar and tile keys, held still for a moment,
  become the trackpad, as the space bar does on iPhone.
- **The order of pieces is their priority.** When the screen is too small, the last pieces
  in a spot drop off first; keys never shrink below half their designed size (`MIN_SCALE`) to make room.
- **One posture, one orientation, one arrangement.** Each way of holding the device keeps its
  own layout, and its own computer if chosen.

## 3. Writing

For words in the apps, in docs and in code comments:

- Plain words, short sentences, the person's view ("Pair a new phone", not "Initiate pairing").
- Name things by what they are on screen: "the space bar", "the camera ring", "the gap
  between the halves".
- Buttons are verbs; settings say what they do when on ("Tap Shift for one capital").
- No exclamation marks, no emoji, no jargon (no "SPAKE2" in the app; it belongs in the docs).

## 4. Code

- **Pure core, thin shell.** Every decision is a function in `myboard-core` from values to
  values, tested as data. Swift and the Mac host only draw, read input and move bytes.
- **One file, one idea.** Each file opens with a comment saying what it does and how it
  fits, written for someone new to Rust or Swift.
- **Small functions with names that read as sentences**: `clear_of`, `space_to_hinge`,
  `with_mode`. Tests read the same way: `one_hand_on_the_open_duo_sits_whole_on_the_right_panel`.
- **Numbers are named constants with a comment** saying the unit and why that value
  (`STRIP: f64 = 1.25`, "how deep a strip of buttons is, in keys").
- **Nothing panics in front of the person.** No `clamp` on values that could be NaN, no
  `unwrap` on input; arranging falls back to the board as designed (`catch_unwind` in the
  FFI). Odd sizes, even zero, are tested.
- **Every privacy promise has a test** ([PRIVACY.md](PRIVACY.md)). A change that sends
  anything new between devices needs its test first.
- **Board shapes live in files, not code** (`style/boards/*.toml`, [DSL.md](DSL.md)). Every
  board must type all of ASCII (`core/tests/ascii.rs`).
- **Before committing:** `cargo fmt`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test`, all clean, with the docs updated in the same commit.
- **Nothing personal in the repo**: no team IDs (`DEVELOPMENT_TEAM: ""`), secrets, personal
  paths or names, in code, docs or screenshots.
- **Adding a Swift file** means regenerating the Xcode project (`./shells/ios/setup.sh`), which
  clears your signing team; set it again in Xcode.
