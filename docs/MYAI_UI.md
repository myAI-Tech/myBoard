# myBoard and the myAI UI library

myBoard is part of the myAI platform. The platform's shared components live in
[`@myai-tech/myui`](https://github.com/myAI-Tech/ui), and this page says what myBoard can
share with it, what stays myBoard's own, and how both should handle overflow, form factors
and motion.

## What myAI UI is

- **React on the web.** shadcn/ui-style primitives (Button, Switch, Slider, Sheet, Dialog,
  Tabs, …) and larger composites (workspaces, canvases, chat), shown in Storybook.
- **Styled with tokens.** CSS variables in `src/styles/theme.css` (`--background`, `--primary`,
  `--accent`, …), with light, dark and a `myai` night theme.
- **Kept free of any one app.** No data fetching, no domain models; apps pass in props.

## What myBoard is

- **Native.** SwiftUI on iPhone, the Duo and iPad, and a SwiftUI menu-bar app on the Mac.
  None of it runs in a browser.
- **Drawn from a Rust core.** The core lays out every key, tile and button as rectangles;
  Swift only paints them. See [COMPONENTS.md](COMPONENTS.md).
- **Private by design.** Nothing leaves the phone, the local link or the computer, so it
  can't load a web view or a package from a server ([PRIVACY.md](PRIVACY.md)).

## Does it fit?

| layer | shared? | why |
|---|---|---|
| **Design tokens** (colours, corner radius, type sizes) | **Yes, share them** | Tokens are plain values. Both can read one list. |
| **Settings controls** (toggles, sliders, menus, sheets) | **No, the names only** | On iOS these are Apple's own controls, which people expect. Use the same names and wording as myAI UI (Switch, Slider, Sheet) so the docs line up. |
| **The board, keys, tiles, button grids, trackpad, camera ring** | **No, they stay myBoard's** | They're touch surfaces laid out by the Rust core and drawn natively at 120 Hz. A React version would run a second layout engine. |
| **A board preview for the web** | **Later, if wanted** | The core is pure Rust with no system calls, so it can be built for WebAssembly. A `BoardPreview` in myAI UI could draw the same rectangles the phone does: useful for docs, Storybook and a board editor, and it can't send anything anywhere. |

**Recommendation:** share the tokens now, keep the components in myBoard, and add the web
preview only when a myAI app needs to show or edit a board.

## Sharing tokens

myBoard's theme (`style/themes/default.toml`) and myAI UI's `theme.css` name colours
differently. A small map keeps them in step:

| myBoard | myAI UI | value |
|---|---|---|
| `background` | `--background` | `#060709` |
| `cap` | `--card` | `#1c1c1f` |
| `legend` | `--foreground` | `#dbdbe0` |
| `accent` | `--primary` (and `--ring`) | `#e9452a` |
| `cap_pressed` | `--secondary` | `#404045` |
| `waiting` | `--chart-4` | `#ff9f0a` |

Suggested steps, smallest first:
1. Add a `myboard` theme block to myAI UI's `theme.css` with the values above, so a web page
   about myBoard looks like the app.
2. Later, keep one token file (TOML or JSON) and generate both `theme.css` and the core's
   theme from it, with a test in each repo that the values match.

myAI UI's own `myai` theme uses violet (`#8b7cf8`) as its primary. myBoard keeps the icon's
orange; the platform can decide whether orange becomes a shared accent.

## Overflow and form factors

myAI UI fits pages to screens with breakpoints (`use-mobile.ts`, sidebars that collapse).
myBoard can't: a keyboard has to keep every key at a size a thumb can hit. So myBoard
overflows by **priority**, not by breakpoint:

1. Each spot's stack is in priority order; the last pieces drop off first.
2. Narrow gaps between halves are dropped, not squeezed.
3. Button grids show fewer buttons before they get small.
4. Keys shrink last, and never below half size.
5. Each posture and orientation remembers its own arrangement, so the phone sideways, the
   Duo open and the Duo closed are three layouts, not one stretched.

Recommendations as the review work lands:
- **Flexbox-style groups** (merge and split spots, choose a flow direction) should keep this
  priority order as their overflow rule, so a group never squeezes keys.
- **Name the form factors once**, in the core (`Posture` × orientation), and use those names
  in docs and in any web preview, the way myAI UI names its breakpoints.
- **A web preview should take the same inputs** (screen size, hinge, cutouts), so it shows
  exactly what the phone would.

## Motion

myAI UI animates with `motion/react` (fades and slides on panels and the login page). On
iOS the same feel comes from SwiftUI's springs. Suggested rules for myBoard:

| when | motion | why |
|---|---|---|
| a held key turns into a trackpad | fade, 0.15 s (already there) | shows the change without moving anything |
| arranging, modes, stacks | spring between layouts (about 0.3 s) | you see where each piece went |
| the control pill pulled out into the control centre | follows the finger, then a spring | feels like Control Centre |
| tiles dropping off as space shrinks | fade out | you see what went, not a jump |
| while typing | none | nothing moves under a finger |

Respect Reduce Motion: with it on, every one of these becomes a plain fade or an instant
change. The core never animates: it returns the start and end layouts, and Swift moves
between them.
