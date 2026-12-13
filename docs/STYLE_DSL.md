# Style and board files

Every myBoard app draws from the same two kinds of file, so they look alike and a new layout
needs no code. They're TOML: readable, commented, and parsed by `myboard-core` (which hands
each app finished key frames and colours, never raw files).

## `style/theme.toml`: the look

Colours are `#rrggbb` or `#rrggbbaa`. Sizes are in key **units** (1 = one key's pitch) or
points where it says so. See the file itself for every field.

## `style/boards/<name>.toml`: a layout

A board has one or two **halves**, each a list of **rows**, each row a list of **keys**.

```toml
name = "split"          # how apps refer to it
columns = 6             # each half's width in key units; every row must add up to it

[[half]]
side = "left"
rows = [
  "esc 1 2 3 4 5",
  "tab q w e r t",
  "sym a s d f g",
  "shift:2 z x c v",
  "ctrl alt cmd space:3",
]
```

A key is its **id**, optionally `:width` (in units, default 1) and `/part` for a key that
shares a slot: `up/top` and `down/bottom` stack in one slot, `left/l` and `right/r` sit side by
side. Ids are the names in `docs/KEYS.md` (letters, digits, punctuation names like `slash`,
and `esc tab shift ctrl alt cmd space enter backspace sym num up down left right`).

The core checks every board when it loads: each row adds up to `columns`, no key is unknown,
every printable ASCII character is reachable (directly, with Shift, or on the Sym layer).

### Layers

```toml
[layer.sym]             # while Sym is on, these keys type something else
q = "!"                 # a character: the core finds the key + Shift that types it
a = "-"
tab = "`"
```

`[layer.num]` works the same for boards with no number row.

### Choosing a board

Apps don't pick files; the core picks by posture: `slab` (phone sideways), `one-handed`,
`duo-open`, `duo-closed`, `pad`. `style/boards/index.toml` maps each posture to a board.
