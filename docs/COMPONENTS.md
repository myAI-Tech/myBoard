# Component guide

Every piece you see or touch in myBoard: what it is, where its decisions are made, and
where it's drawn. The rule throughout: **the core decides, the shell draws**. A component's
behaviour is a pure function in `core/` (tested as data); the Swift file only paints its
rectangles and passes touches back. The look is in [STYLE_GUIDE.md](STYLE_GUIDE.md); the
folder map is in [INDEX.md](../INDEX.md).

How a component reaches the screen:

```
board file (style/boards/*.toml) ─┐
theme (style/themes/default.toml) ├─► core: layout → arrange → tiles → face ─► ffi: Keyboard ─► Swift draws
screen (size, hinge, camera)      ─┘                                                ▲
                                   touches ─► core: input (reduce) ─► events ─► Link ─► computer
```

## The board

| component | what it is | decided in | drawn in |
|---|---|---|---|
| **Board** | the keys from a board file, placed on this screen | `core/src/dsl.rs` (reads the file), `layout.rs` (places keys round the hinge and cameras) | `KeyboardScreen.swift` |
| **Key** | one key in its well: legend, press state, layer | `face.rs` (what it shows), `input.rs` (what a touch does), `keys.rs` (what it types) | `KeyboardScreen.swift` |
| **Layers** | Fn, Sym, Shift: the same keys showing other characters while a key is held | `dsl.rs` (`[layer.*]` in the board file), `input.rs` (`layered`) | the key legend dims to `dimmed_layer` when unused |
| **Shift toggle** | tap Shift for one capital instead of holding it (a setting) | `input.rs` (`Tuning.shift_toggles`, `shift_once`) | "One capital" in `ControlCenter.swift` |
| **Arrangement** | your own size, position, split and height for this posture and orientation | `arrange.rs` (`Arrangement`, `arrange`) | `Arrange.swift` |
| **Modes** | Bridge (one block), Split (halves apart), One hand, Full screen, Hex | `arrange.rs` (`Mode`, `with_mode`) | chips in `Arrange.swift` |
| **Hex** | hexagon keys in a honeycomb, each row half a key along from the last; sized and moved like Bridge (pinch, edge handles). Each key's rectangle is the part of its hexagon that's its alone, so no two overlap; the app draws the hexagon round it. Tile buttons become honeycomb clusters | `arrange.rs` (`honeycomb`, `HEX_ROW`), `tiles.rs` (`cluster`), `Layout.hex` | `Hexagon` and `CapShape` in `KeyboardScreen.swift` |
| **Swipe typing** | slide one finger from a letter across the others and lift: the word whose shape the slide follows is typed, then a space. Letters wait to type until they lift (or the next key goes down), so a slide never types its first letter. Always on in Hex; a toggle in the Pro tab for every style | `glide.rs` (`decode`), `input.rs` (`Finger::Glide`, `Output::Glide`), ffi `type_glide` | "Swipe typing" in the Pro tab, `ControlCenter.swift` |
| **Quick styles** | hold Q to switch to the next of your chosen styles (by default the sweep, Hex, the plain board); the choice is saved like any arrangement | `holds.rs` (Q, `Action::NextStyle`), `input.rs` (`Output::NextStyle`), ffi `next_style`, `set_quick_styles` | "Quick styles" in the Pro tab, `ControlCenter.swift` |
| **Thumb arc** | each half fanned round its thumb | `arrange.rs` (`fan`) | as keys |
| **Bubbles** | AssistiveTouch-like discs floating over the glass, up to three, dragged in Arrange: Fingers (hold it and another finger swipes as 3 or 4 fingers, scrolls as 2, or drags as 1 with the click held; slide on it to change the count) and modifier bubbles (hold for Shift, Ctrl+Alt or Cmd; tap to lock them on) | `bubbles.rs`, `input.rs` (`Finger::Bubble`, `Finger::Swiping`, `latched`) | board in `KeyboardScreen.swift`; Pro tab in `ControlCenter.swift` |
| **Hold keys** | keys that do something else held a moment alone (0.45 s): Sym opens emoji, Q switches style, W searches, O takes a screenshot; a tap still types. Each has a coloured corner (grey handles, yellow the computer's own, blue yours) and the control centre's "Hold keys" pill shows the legend | `holds.rs`, `input.rs` (`tick`, `act`) | `HoldCorner` in `KeyboardScreen.swift`, legend in `ControlCenter.swift` |
| **Free edit** | the Arrange bar's four-arrow button: a plain flat board that moves and sizes wherever it's dragged, out of any style (the sweep, Hex); tap again for the style it had. Styles themselves move too: the one-thumb sweep goes where it's dragged, kept on the glass | `arrange.rs` (the sweep shifted by `dx`, `dy`) | `toggleFreeEdit` in `KeyboardModel.swift`, `ArrangeBar` |
| **Edge handles** | in Arrange, the outline's corners and side midpoints: pull a side for wider or taller keys, a corner for both; the side across stays put. On the one-thumb sweep, across changes its reach. Pinch stays for a quick size | — | `ArrangeOutline`, `Arranger.pulled` in `Arrange.swift` |
| **One-handed grip** | on the one-thumb sweep, a grip at its top corner by the thumb: up for taller, away from the thumb for further reach. One finger, where G+H and 1+0 need two | `arrange.rs` (`Sweep`) | `oneHandGrip` in `KeyboardScreen.swift` |
| **Curve and reach** | sliders in the control centre's Arrange tab: how far the arc bends (0 flat to 1), and how far across the one-thumb sweep reaches (0.5 to 1). The sweep keeps keys about square whatever the height | `arrange.rs` (`curve`, `reach`, `Sweep`) | `ArcSlider` in `Arrange.swift` |
| **Handles** | hold G+H and pull to split or join; hold 1+0 and drag to move up or down. Each edge follows the thumb on it, and the two keys never type (G, H, 1 and 0 wait a moment for their partner) | `handles.rs`, `input.rs` (`is_handle_key`) | live, through the board |
| **Pointing stick** | a ring round the camera (or where you drag it) that moves the pointer | `arrange.rs` (`stick`, `stick_at`), `input.rs` | `KeyboardScreen.swift` |
| **Camera menu** | the ring round the camera, which keys keep clear of; tap for the control centre | `arrange.rs` (`beside` the ring) | `cameraMenu` in `KeyboardScreen.swift` |
| **Island** | on the closed Duo, a black pill round the camera drawn like the Dynamic Island's compact look: the computer (tinted by the connection, with its number) at one end, Keys or Trackpad at the other. Tap: it grows into the controls (computer, Trackpad/Keys, Arrange, pause, …). Hold: the control centre. It stays by the camera; keys and tiles keep clear of it | `arrange.rs` (`island`) | `island` in `KeyboardScreen.swift` |
| **One-handed arc** | Held upright with no hinge, every arc is this one sweep, never split halves: One hand, the thumb arc, and the closed Duo's default. One hand, held upright: the whole board joined and fanned round the holding thumb along the bottom, full width; the camera's side picks the thumb unless you choose one | `arrange.rs` (`one_thumb_arc`, `holding_hand`) | as keys; "One hand" in the control centre |

## The glass round the keys

| component | what it is | decided in | drawn in |
|---|---|---|---|
| **Spot** | free glass: Above, Below, Left, Right, Between the halves; kept off the hinge | `tiles.rs` (`spots`, `off_hinge`) | — |
| **Stack** | up to three pieces in a spot, in order; when space runs out, the last ones drop off first | `tiles.rs` (`Stack`, `cut`) | the pieces' outlines in Arrange: − takes one out, the bar's + opens the palette (at the end away from the keys), a piece dragged from the palette goes first (`ArrangeSpots` in `Arrange.swift`) |
| **Tile** | what a piece is: Trackpad, Touch Bar (esc, F1 to F12), Media keys (brightness, apps, music, volume), Screenshot & system (screenshots, recording, emoji, lock, force quit, sent as the Mac's own shortcuts), Gesture keys, Empty | `tiles.rs` (`Tile`, `place`) | `KeyboardScreen.swift` |
| **Extra rows** | Touch Bar, Media keys, Screenshot & system and Gesture keys switched on or off as round toggles; on puts the row just above the keys | `tiles.rs` (`Tiles::with_row`), ffi `with_row` | "Rows" in `ControlCenter.swift`, and the Arrange palette |
| **Control centre** | the "…" button, the camera ring and a held island open it. Tabs: Controls (round toggles for typing, trackpad, Arrange, one capital, back pad, status bar; the rows as toggles; pills for computer, one hand and icon), Arrange (modes, arc, stick, trackpads, split), Screens (Pro: turn to switch computers, every way of holding the device listed with its computer) and Pro (bubbles, quick styles, and what's coming). Sideways on the closed Duo the tabs stand in the camera's column | — (settings only) | `ControlCenter.swift`, `ArrangeTab` in `Arrange.swift` |
| **Camera column** | sideways on the closed Duo: the column the camera sits in, kept from the keys; a trackpad runs along it above (or below) the status iOS draws by the camera, and the island is the ring itself | `arrange.rs` (`camera_column`, `status_by`) | as tiles |
| **Button grid** | a tile's buttons laid out to fit: a row along a strip, a column or block between halves, biggest buttons first | `tiles.rs` (`grid`, `SMALLEST`) | as keys, with an SF Symbol |
| **Trackpad area** | etched glass that moves the pointer, scrolls and clicks; space and tile keys become one when held still | `input.rs` | `KeyboardScreen.swift` |
| **Back trackpad** | the open Duo's outer screen (or a practice pad) as a trackpad from behind | `rearpad.rs`, `gestures.rs` | `BackPad.swift`, `BackCamera.swift` |

## Around the board

| component | what it is | where |
|---|---|---|
| **Top bar** | status dot (connected, waiting, paused), computer name, Arrange, Pair, "…"; on the closed Duo the island takes its place | `KeyboardScreen.swift` |
| **"…" menu** | in groups: Arrange and pause; extra rows; typing; computer; look (Dynamic Island, app icon) | `KeyboardScreen.swift` |
| **Pair sheet** | scan the computer's QR code or type its 6-digit code; pick or forget a computer | `PairSheet.swift`, `Scanner.swift`; checks in `pairing.rs`, `pairlink.rs` |
| **Positions** | a computer for each way you hold the device | `Positions.swift` |
| **Widgets** | Switcher (pick the computer) and Trackpad (open as a trackpad) | `Widgets/Widgets.swift`, `Shared.swift` |
| **App icons** | the "my" keyboard in light, dark and four alternates | `shells/icon/`, `AppIcons` in `KeyboardScreen.swift` |
| **Mac menu-bar app** | who's connected, the pairing QR code, Start again, settings | `shells/macos/App/` (runs `hosts/macos`) |

## Fitting every form factor

One board file serves every screen. What changes is the arrangement, and each posture and
orientation keeps its own:

| screen | what happens |
|---|---|
| plain phone, sideways | Bridge or Split across the whole screen, keys clear of the camera ring |
| open Duo, hinge across | halves either side of the hinge; nothing is placed on it |
| open Duo, hinge upright | one space bar can span the hinge; One hand sits whole on the right panel |
| closed Duo | the single screen, keys clear of the side camera |

**Overflow, in order** (what gives way as the screen gets smaller):
1. The last pieces of each spot's stack drop off.
2. A Between spot narrower than one key is dropped.
3. Button grids show fewer, smaller buttons, down to `SMALLEST`.
4. The board scales down, never below `MIN_SCALE` (One hand narrows a little further).
5. If the screen has no size at all (mid-fold), the last good layout stays.

## Motion

Layout changes are instant, because they only happen when no key is held. The one
animation is the trackpad hint (0.15 s ease-out) when held keys turn into a trackpad. See
[MYAI_UI.md](MYAI_UI.md) for where motion should go next.

## Adding a component

1. Write its decisions in `core/` as a pure function, with a test that reads as a sentence.
2. Expose only what Swift needs in `ffi/` (plain records, no logic).
3. Draw it in one Swift file, with a header comment saying what it is and where its
   decisions live.
4. Add a row here, and to [INDEX.md](../INDEX.md) if it's a new file.
5. If it sends anything new between devices, add its privacy test first ([PRIVACY.md](PRIVACY.md)).
