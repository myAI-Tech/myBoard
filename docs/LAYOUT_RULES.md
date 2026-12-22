# Layout rules

Every screen myBoard draws follows one set of rules. They're written down here, enforced in one
place in the core (`core/src/rules.rs`, `rules::check`), and tested over every built-in board,
on every screen it's used on, in every style, with no rows, every row or rows to the side, and
left where it lands or dragged as far as it goes each way (`core/tests/rules.rs`). A change that
breaks one fails the build, naming the rule and the case.

To see any case as a picture:

```bash
cargo run -q -p myboard-core --example preview -- board=duo-closed w=461 h=678 \
    camera=395,30,34,34 mode=onehand above=touchBar > board.svg
```

The picture shows the keys, rows of buttons, trackpads, the island and the status iOS keeps by
the camera (outlined red), and lists any rule the layout breaks under it.

## The board and the glass round it (core)

| # | rule | how it's kept |
|---|---|---|
| 1 | **On the glass.** Every key, button and trackpad is on the screen, 4 points in from its edges (`EDGE`), and below the top bar. | Keys are placed in the glass inset by `EDGE`; a board moved too far is nudged back, by its keys' turned footprints. Spots for rows and trackpads start from the same inset glass. |
| 2 | **Clear of the system.** Nothing sits on the island round the camera or on the clock, battery and Wi-Fi iOS draws beside it; no key sits on the bottom 20 points, where a swipe goes home. | `Layout.keep_clear` (island and status) is kept clear by keys (they go to the glass beside it) and by rows (cut short). `HOME_EDGE` for keys. |
| 3 | **Once.** Each key is on the screen once (a space bar under each thumb, or a modifier on each side, is meant twice), and each row of buttons is in one place. | A joined space bar is one key. `tiles::place` shows a row only in the first spot it's saved in; the app moves a row out of its old spot when it's put in a new one. |
| 4 | **Apart.** No two keys overlap; no key, button or trackpad sits on another. | Spots are the glass left round the keys, with a margin. |
| 5 | **Big enough to hit.** No key's short side under 45% of the board's typical key (half keys, like a laptop's arrows, are fine; slivers aren't); no button under 24 points. | `tiles::grid` never makes buttons under 24 points: fewer fit instead. |
| 6 | **Keys first.** Keys are placed first, and the free glass is shared out round them after, so rows and trackpads never squeeze the keyboard. Upright at full size the keyboard takes at least 22% of the glass's height. | The order in `arrange`. |

## The app's own controls (Swift)

The shell draws only what the core decided, plus its own controls. Those follow these rules:

| # | rule | where |
|---|---|---|
| 7 | **One place for the menu in each orientation.** With a camera ring (the closed Duo): the tabs stand in the camera's column, past the status. Upright, a short stack of pills under the clock and battery (like Mail's controls there), the panel beside them. Sideways, the tabs run the column's length and the panel is a narrow column beside them, rising from the dock towards the trackpad's end. Elsewhere: the top bar, the tabs a row across the panel's top. | `ControlCenter.railFrame`, `ControlCenter.body` |
| 8 | **Never on the system's glass.** Bars and panels are trimmed off the camera's column where the status is (`Picture.besideCamera`). | `KeyboardScreen.swift` |
| 9 | **Editing never covers what's edited.** In Arrange the pieces palette stays hidden behind the bar's +, and opens at the end of the glass away from the keys. | `ArrangeSpots.palette` |
| 10 | **One way out of any style.** Free edit (the Arrange bar's four arrows) gives a plain flat board that goes and sizes anywhere; tapping it again goes back to the style. | `KeyboardModel.toggleFreeEdit` |

## Saved arrangements

An arrangement saved before a rule changed can break it once loaded. When that happens the app
starts the offending part fresh rather than showing a broken screen: arrangements saved before
the one-thumb sweep moved with a drag load with their offsets cleared (`Arrangements.load`,
`version`).
