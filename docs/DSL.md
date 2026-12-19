# Board and theme files

Every myBoard app draws from the same two kinds of file, so the apps look alike and a new
layout needs no code. Both are TOML: readable, commentable, and parsed by `myboard-core`, which
hands each app finished key rectangles and colours, never raw files.

```
style/
  boards/
    index.toml              which board each posture uses
    split.toml              Duo open, iPad, phone upright
    iphone-landscape.toml   phone sideways: halves at the edges, 2u x 2u Return
    duo-closed.toml         the closed Duo's outer screen: one block
    duo-thumbs.toml         Duo open, back screen as trackpad: all keys on the front
  themes/
    default.toml            colours, key shape, top bar, feel
  gestures.toml             what each two-handed spread or pinch on the back does
                            (see REAR_TRACKPAD.md)
```

The core checks every file when it loads and refuses one with a problem, saying which board,
half and row is wrong. Unknown fields are refused too (a typo like `colums` is an error, not
silently ignored).

## Boards: `style/boards/<name>.toml`

### The whole board

```toml
name = "iphone-landscape"   # how the index and other boards refer to it
columns = 6                 # each half's width in key units (a half can override it)
fit = "width"               # "width" (default) or "stretch"
gap = 1.0                   # key units between the halves; 0 makes one block (default 1)
margin = 8                  # points kept clear around the board (default 8)
inherits_layers = "split"   # start from another board's layers (optional)
```

A **key unit** (1u) is one key's pitch: the distance from one key to the next. The layout engine
picks the pitch for the screen; everything in a board file is in units, except `margin` and
reserves, which are in points.

`fit` says how keys grow:

- `width`: square keys, as big as the width allows, then capped so every row fits the height
  and no key passes `unit.max_mm`.
- `stretch`: the same pitch across, then rows grow taller into spare height, up to
  `unit.row_max`. For tall, narrow panels.

### `[unit]`

```toml
[unit]
max_mm = 19.0    # never bigger than this (a laptop key is about 19 mm). Default 19
min_mm = 9.0     # smaller than this and the layout reports `cramped`. Default 9
row = 1.0        # a row's height in units (1 = square keys). Default 1
row_max = 1.4    # with fit = "stretch", the tallest a row may grow. Default 1.4
```

### `[[half]]`: one or two halves

```toml
[[half]]
side = "right"        # "left" or "right"
anchor = "edge"       # "edge" or "hinge" (default)
columns = 7           # optional: overrides the board's `columns`
rows = [
  "6 7 8 9 0 minus backspace",
  "y u i o p enter:2x2",
  "h j k l semicolon",
  "b n m comma period slash quote",
  "space:3 alt left up/top down/bottom right",
]
```

`anchor` says where a half sits when the keys don't fill the width (the height or `max_mm`
capped them):

- `edge`: against its own screen edge, under the thumbs.
- `hinge`: against the hinge (the open Duo) or, with no hinge, the middle, `gap` units from the
  other half. With a hinge running top to bottom, each half is sized to fit its own panel.

A board with a single half is one block, centred.

### Rows and keys

A row is the keys left to right, separated by spaces. Each key is:

```
id[:width[xheight]][/part]
```

| written            | means                                                           |
|--------------------|-----------------------------------------------------------------|
| `q`                | the Q key, 1u                                                   |
| `shift:2`          | 2 units wide                                                    |
| `enter:2x2`        | 2 wide and 2 rows tall: it also fills that space in the row below |
| `up/top down/bottom` | two keys stacked in one slot (the MacBook arrows)             |
| `left/l right/r`   | two keys side by side in one slot                               |

Every row must add up to its half's `columns` exactly. A tall key's columns count toward the rows
it reaches: under `y u i o p enter:2x2` in a 7-wide half, the next row has 5 units of keys and
Return fills the last 2.

Key ids: the letters `a`-`z`, the digits `0`-`9`, and

```
esc tab backspace enter (or return) space shift ctrl alt alt_right cmd
up down left right sym num
grave minus equal bracket_left bracket_right backslash semicolon quote comma period slash
```

`sym` and `num` switch layers and send nothing themselves.

### `[[reserve]]`: space the keys leave alone

```toml
[[reserve]]
name = "bar"            # the app's top bar
edge = "top"            # top, bottom, left or right
size = 54               # points

[[reserve]]
name = "camera"
corner = "bottom-right" # top-left, top-right, bottom-left or bottom-right
size = [36, 36]         # points: [width, height] (one number for a square)
```

An `edge` strip is cut off before the board is laid out. A `corner` box is avoided: if a key
would land on it, the board is laid out again in a smaller box (narrower, or shorter, whichever
keeps bigger keys). Apps also pass in rectangles to avoid that only the OS knows at run time,
like the camera cutout, and those are avoided the same way.

### `[trackpad]`

```toml
[trackpad]
place = ["above", "between"]   # any of: "above", "between"
share = 0.2                    # with "above": the least share of the height it keeps
```

- `above`: the space above the board. `share` of the height (under any edge reserves) is kept
  for it before the board is sized; the board is then centred vertically in the rest.
- `between`: the gap between the halves, when it's at least half a key wide.

### `[layer.sym]`, `[layer.num]` and `[layer.shift]`

While a layer is on, its keys type something else:

```toml
[layer.sym]
q = "!"        # a character: the core finds the key, and Shift if needed, that types it
l = "?"        # sends Shift + /
tab = "`"      # with Shift also held, this types ~

[layer.num]
q = "1"
tab = "esc"    # a key name, for keys that type no character
```

`[layer.shift]` is what a key types with Shift where that differs from a Mac keyboard. The
built-in boards make it work as on a phone (the key shows it too):

```toml
[layer.shift]
period = "?"   # not >
comma = "!"    # not <  (both still on Sym)
slash = "\\"  # not ?, so both slashes are on one key
```

The character replaces the shifted one exactly: if it needs no Shift (backslash), the held
Shift is let go for that key, so it isn't typed as `|`.

A value of one character is that character; a longer value is a key id. Layers only work on
boards that have the switch key (`sym`, `num` or `shift`). With `inherits_layers`, a board starts from
another board's layers and its own entries win.

### Checks when the boards load

Besides the shape checks above, the core makes sure every board can type every printable ASCII
character (space to `~`): directly, with Shift, or through a layer. A board that can't is
refused, naming the characters it's missing.

## The posture index: `style/boards/index.toml`

Apps don't pick files; the core picks by posture:

```toml
slab       = "iphone-landscape"   # a phone held sideways
one-handed = "split"              # a phone held upright
duo-open   = "split"              # the Duo opened flat
duo-closed = "duo-closed"         # the Duo's outer screen
duo-thumbs = "duo-thumbs"         # the Duo open, its back screen as the trackpad
pad        = "split"              # an iPad
```

## Themes: `style/themes/<name>.toml`

```toml
name = "default"

[colors]                 # tokens, "#rrggbb" or "#rrggbbaa"
background   = "#060709" # the glass
base         = "#000000" # the well each key sits in
cap          = "#1c1c1f"
cap_pressed  = "#404045"
legend       = "#dbdbe0"
bar          = "#0f0f0f"
accent       = "#0a84ff"
ok           = "#30d158"
waiting      = "#ff9f0a"
paused       = "#ffd60a"

[keys]                   # fractions of the key pitch
gap          = 0.10      # space between caps
corner       = 0.12      # corner radius
legend_size  = 0.34
label_size   = 0.20
preview_size = 0.50
dimmed_layer = 0.3       # opacity of whichever layer (keys or trackpad) isn't in use

[bar]                    # the top bar, points
height_pt    = 54
button_pt    = 40
padding_pt   = 12
spacing_pt   = 8

[feel]
drag_threshold_pt = 6    # travel that turns a touch off the keys into the trackpad
idle_revert_s     = 0.8  # auto-trackpad goes back to keys after this
pointer_speed     = 1.6
acceleration      = 1.0
```

Apps ask for a colour by token (`theme.color("cap")`), never a raw value. All ten tokens above
are required; a theme may add more. Key rectangles from the layout are whole cells that touch
their neighbours (so every touch on the board hits a key); apps draw the cap inset by
`keys.gap`.
