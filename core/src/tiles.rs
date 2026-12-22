//! Tiles: what goes in the free glass round the keys.
//!
//! Once the keys are placed, the glass left over splits into **spots**: above the board, below
//! it, either side, and between the halves. Each spot holds one **tile**, chosen in Arrange:
//!
//! | tile        | what it is                                                            |
//! |-------------|-----------------------------------------------------------------------|
//! | Trackpad    | a trackpad area (the default, as before)                              |
//! | Touch Bar   | Esc and F1 to F12 in a row, like the strip above a laptop's keys      |
//! | Gestures    | buttons for the computer's own gestures: Mission Control, App Exposé, |
//! |             | the desktop either side, Spotlight, switch app                        |
//! | Media       | a laptop's top row: brightness, the app launcher, music, volume       |
//! | System      | the computer's own shortcuts: screenshots, screen recording, lock,    |
//! |             | emoji, force quit                                                     |
//! | Empty       | plain glass                                                           |
//!
//! A tile is laid out into **buttons**, each with an [`Action`]: a key, a key with modifiers,
//! or a swipe (which each host turns into its own gesture, so the phone needn't know which OS
//! it's talking to). Touches on a button go to the reducer as [`crate::layout::Zone::Tile`].
//!
//! Pure functions: [`spots`] finds the free glass, [`place`] fills it.

use crate::dsl::Side;
use crate::geometry::Rect;
use crate::keys::{KeyId, Modifiers};
use crate::layout::PlacedKey;
use crate::protocol::{Direction, MediaKey};

/// Where on the free glass a tile can go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Spot {
    Above,
    Below,
    Left,
    Right,
    Between,
}

impl Spot {
    pub const ALL: [Spot; 5] = [Spot::Above, Spot::Below, Spot::Left, Spot::Right, Spot::Between];
}

/// What a spot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tile {
    Empty,
    Trackpad,
    TouchBar,
    Gestures,
    Media,
    System,
}

impl Tile {
    /// Every tile, in the order Arrange offers them.
    pub const ALL: [Tile; 6] = [Tile::Trackpad, Tile::TouchBar, Tile::Media, Tile::System, Tile::Gestures, Tile::Empty];

    /// The tiles that are rows of buttons, which the menu turns on and off as "rows".
    pub const ROWS: [Tile; 4] = [Tile::TouchBar, Tile::Media, Tile::System, Tile::Gestures];

    /// Part of the Pro unlock. None of these yet; macros and machine info will be.
    pub fn is_pro(self) -> bool {
        false
    }
}

/// The pieces in each spot, nearest the keys first: up to [`STACK`] a spot, such as gesture
/// keys with a square of trackpad under them. `None` pieces are unused; a spot with none gets
/// the default (a trackpad, if the board has trackpad areas turned on). When a spot hasn't
/// room for all its pieces, the last ones drop off first: the order is the priority.
/// Plain arrays, so an arrangement stays a small `Copy` value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tiles {
    pub above: Stack,
    pub below: Stack,
    pub left: Stack,
    pub right: Stack,
    pub between: Stack,
}

/// Most pieces in one spot.
pub const STACK: usize = 3;
/// One spot's pieces, in order.
pub type Stack = [Option<Tile>; STACK];

impl Tiles {
    /// The spot's pieces.
    pub fn stack(&self, s: Spot) -> Stack {
        match s {
            Spot::Above => self.above,
            Spot::Below => self.below,
            Spot::Left => self.left,
            Spot::Right => self.right,
            Spot::Between => self.between,
        }
    }

    /// The spot's first piece.
    pub fn get(&self, s: Spot) -> Option<Tile> {
        self.stack(s)[0]
    }

    /// The same, with the spot's pieces set to `stack`.
    pub fn with_stack(self, s: Spot, stack: Stack) -> Tiles {
        match s {
            Spot::Above => Tiles { above: stack, ..self },
            Spot::Below => Tiles { below: stack, ..self },
            Spot::Left => Tiles { left: stack, ..self },
            Spot::Right => Tiles { right: stack, ..self },
            Spot::Between => Tiles { between: stack, ..self },
        }
    }

    /// The same, with the spot's first piece set to `t`.
    pub fn with(self, s: Spot, t: Option<Tile>) -> Tiles {
        let mut stack = self.stack(s);
        stack[0] = t;
        self.with_stack(s, stack)
    }

    /// Whether `t` is anywhere.
    pub fn has(&self, t: Tile) -> bool {
        Spot::ALL.iter().any(|&s| self.stack(s).contains(&Some(t)))
    }

    /// The same with the row `t` turned on or off, as the menu's toggles do. On puts it above
    /// the keys, nearest them (if it isn't anywhere yet; a full stack loses its last piece).
    /// Off takes it out of every spot, and the pieces after it move up.
    pub fn with_row(self, t: Tile, on: bool) -> Tiles {
        if on == self.has(t) {
            return self;
        }
        let rebuilt = |s: Spot, first: Option<Tile>| {
            let kept = self.stack(s).into_iter().flatten().filter(|&p| p != t);
            let mut stack: Stack = [None; STACK];
            for (slot, piece) in stack.iter_mut().zip(first.into_iter().chain(kept)) {
                *slot = Some(piece);
            }
            stack
        };
        Spot::ALL.iter().fold(self, |tiles, &s| {
            let first = if on && s == Spot::Above { Some(t) } else { None };
            tiles.with_stack(s, rebuilt(s, first))
        })
    }
}

/// What a tile's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// A key, as if typed on the board (with whatever modifiers are held there).
    Key(KeyId),
    /// A key with these modifiers added (Cmd+Space).
    Chord(KeyId, Modifiers),
    /// A three-finger swipe: the host does its own gesture (Mission Control for up).
    Swipe(Direction),
    /// A media key: volume, brightness, music, the app launcher.
    Media(MediaKey),
    /// Switch the keyboard to the next of your quick styles (say, from the sweep to Hex and
    /// back). The app does it; nothing is sent to the computer.
    NextStyle,
}

/// One button on a tile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Button {
    pub rect: Rect,
    /// A short word for the cap, and an SF Symbol name the iPhone app may draw instead.
    pub label: &'static str,
    pub symbol: Option<&'static str>,
    pub action: Action,
}

/// A tile in its spot, with its buttons laid out.
#[derive(Debug, Clone, PartialEq)]
pub struct PlacedTile {
    pub spot: Spot,
    pub tile: Tile,
    pub rect: Rect,
    pub buttons: Vec<Button>,
}

/// The free glass round the keys, as spots. `margin` keeps a little glass between the keys and
/// any tile (so a tap that just missed a key still types it); spots smaller than `smallest`
/// either way are left out.
pub fn spots(keys: &[PlacedKey], area: Rect, margin: f64, smallest: f64) -> Vec<(Spot, Rect)> {
    let bounds = |it: &mut dyn Iterator<Item = &PlacedKey>| it.map(|k| k.rect).reduce(|a, b| a.union(&b));
    let Some(board) = bounds(&mut keys.iter()) else { return Vec::new() };
    let m = margin;
    let above = Rect::new(area.x, area.y, area.width, board.y - m - area.y);
    let below = Rect::new(area.x, board.max_y() + m, area.width, area.max_y() - board.max_y() - m);
    let left = Rect::new(area.x, board.y, board.x - m - area.x, board.height);
    let right = Rect::new(board.max_x() + m, board.y, area.max_x() - board.max_x() - m, board.height);
    let half = |s: Side| bounds(&mut keys.iter().filter(move |k| k.side == s));
    let between = match (half(Side::Left), half(Side::Right)) {
        (Some(l), Some(r)) if r.x - l.max_x() > 2.0 * m => {
            let (top, bottom) = (l.y.min(r.y), l.max_y().max(r.max_y()));
            Some((Spot::Between, Rect::new(l.max_x() + m, top, r.x - l.max_x() - 2.0 * m, bottom - top)))
        }
        _ => None,
    };
    [(Spot::Above, above), (Spot::Below, below), (Spot::Left, left), (Spot::Right, right)]
        .into_iter()
        .chain(between)
        .filter(|(_, r)| r.width >= smallest && r.height >= smallest)
        .collect()
}

/// Fills each spot with its tile (or `default`), and lays out the tile's buttons. `pitch` is
/// one key unit: buttons are never bigger than a key and a half.
///
/// A row of buttons needs only a strip: it sits against the keys (where a thumb already is),
/// and the rest of a deep spot keeps the default (a trackpad, usually). With `keep_off` (the
/// closed Duo's island and the status under its camera), each piece that would run into it
/// stops short of it; a row of buttons near the keys that's clear of it keeps the full width.
pub fn place(
    spots: &[(Spot, Rect)],
    chosen: &Tiles,
    default: Tile,
    pitch: f64,
    keep_off: Option<Rect>,
) -> Vec<PlacedTile> {
    let strip = pitch * STRIP;
    let clear = |r: Rect| match keep_off {
        Some(k) => clear_of(r, k).filter(|r| r.width >= pitch * 0.5 && r.height >= pitch * 0.5),
        None => Some(r),
    };
    // A row of buttons shows once: if it was saved in two spots, the first spot keeps it.
    let mut seen: Vec<Tile> = Vec::new();
    spots
        .iter()
        .flat_map(|&(spot, rect)| {
            let chosen: Vec<Tile> = chosen
                .stack(spot)
                .into_iter()
                .flatten()
                .filter(|&t| {
                    let row = !matches!(t, Tile::Trackpad | Tile::Empty);
                    let again = row && seen.contains(&t);
                    if row {
                        seen.push(t);
                    }
                    !again
                })
                .collect();
            let pieces = if chosen.is_empty() { vec![default] } else { chosen };
            let mut placed = Vec::new();
            let mut rest = Some(rect);
            for (i, &tile) in pieces.iter().enumerate() {
                let Some(r) = rest else { break };
                let last = i + 1 == pieces.len();
                // How deep this piece is, along the way the spot stacks (away from the keys).
                let depth = match tile {
                    Tile::TouchBar | Tile::Gestures | Tile::Media | Tile::System => match spot {
                        // Between the halves, the buttons' own block (2 x 3 gesture keys).
                        Spot::Between => match grid(count(tile), r, pitch) {
                            Some(g) => g.block(pitch * END).height,
                            None => break, // no room: this piece and the rest drop off
                        },
                        _ => strip,
                    },
                    // A trackpad (or nothing) with more after it: a square between the halves,
                    // two strips deep elsewhere. Last, it has the rest.
                    _ if last => f64::MAX,
                    _ if spot == Spot::Between => r.width,
                    _ => strip * 2.0,
                };
                let (near, far) = cut(spot, r, depth, pitch * 1.5);
                if let Some(near) = clear(near) {
                    placed.push(PlacedTile { spot, tile, rect: near, buttons: buttons(tile, near, pitch) });
                }
                rest = far;
            }
            // Glass left after every piece: the default.
            if let Some(r) = rest.and_then(clear) {
                placed.push(PlacedTile { spot, tile: default, rect: r, buttons: buttons(default, r, pitch) });
            }
            placed
        })
        .collect()
}

/// `r` cut back along its length so it stops short of `keep_off`, from whichever end that's
/// nearer; `r` as it is if they don't meet.
pub fn clear_of(r: Rect, keep_off: Rect) -> Option<Rect> {
    if !r.intersects(&keep_off) {
        return Some(r);
    }
    let cut = if r.width >= r.height {
        if keep_off.mid_x() < r.mid_x() {
            Rect::new(keep_off.max_x(), r.y, r.max_x() - keep_off.max_x(), r.height)
        } else {
            Rect::new(r.x, r.y, keep_off.x - r.x, r.height)
        }
    } else if keep_off.mid_y() < r.mid_y() {
        Rect::new(r.x, keep_off.max_y(), r.width, r.max_y() - keep_off.max_y())
    } else {
        Rect::new(r.x, r.y, r.width, keep_off.y - r.y)
    };
    (cut.width > 0.0 && cut.height > 0.0).then_some(cut)
}

/// `r` cut in two along the way `spot` stacks: the part `depth` deep nearest the keys, and the
/// rest. All of it if what would be left is less than `smallest` deep.
fn cut(spot: Spot, r: Rect, depth: f64, smallest: f64) -> (Rect, Option<Rect>) {
    let across = matches!(spot, Spot::Left | Spot::Right);
    let total = if across { r.width } else { r.height };
    if depth >= total - smallest {
        return (r, None);
    }
    let d = depth;
    let (near, far) = match spot {
        Spot::Above => (Rect::new(r.x, r.max_y() - d, r.width, d), Rect::new(r.x, r.y, r.width, r.height - d)),
        Spot::Left => (Rect::new(r.max_x() - d, r.y, d, r.height), Rect::new(r.x, r.y, r.width - d, r.height)),
        Spot::Right => (Rect::new(r.x, r.y, d, r.height), Rect::new(r.x + d, r.y, r.width - d, r.height)),
        // Below the keys, and between the halves (from the top down).
        Spot::Below | Spot::Between => {
            (Rect::new(r.x, r.y, r.width, d), Rect::new(r.x, r.y + d, r.width, r.height - d))
        }
    };
    (near, Some(far))
}

/// How many buttons a tile has.
fn count(tile: Tile) -> usize {
    match tile {
        Tile::Empty | Tile::Trackpad => 0,
        Tile::TouchBar => TOUCH_BAR.len(),
        Tile::Gestures => GESTURES.len(),
        Tile::Media => MediaKey::ALL.len(),
        Tile::System => SYSTEM.len(),
    }
}

/// How deep a strip of buttons is, in keys.
const STRIP: f64 = 1.25;

/// The touch bar: Esc, then F1 to F12.
const TOUCH_BAR: [(KeyId, &str); 13] = {
    use KeyId::*;
    [
        (Esc, "esc"),
        (F1, "F1"),
        (F2, "F2"),
        (F3, "F3"),
        (F4, "F4"),
        (F5, "F5"),
        (F6, "F6"),
        (F7, "F7"),
        (F8, "F8"),
        (F9, "F9"),
        (F10, "F10"),
        (F11, "F11"),
        (F12, "F12"),
    ]
};

/// The gesture buttons: (word, symbol, action).
const GESTURES: [(&str, &str, Action); 6] = [
    ("Mission", "rectangle.3.group", Action::Swipe(Direction::Up)),
    ("Windows", "rectangle.stack", Action::Swipe(Direction::Down)),
    ("◀ Desk", "arrow.left.square", Action::Swipe(Direction::Right)),
    ("Desk ▶", "arrow.right.square", Action::Swipe(Direction::Left)),
    ("Search", "magnifyingglass", Action::Chord(KeyId::Space, Modifiers::COMMAND)),
    ("Apps", "square.on.square", Action::Chord(KeyId::Tab, Modifiers::COMMAND)),
];

/// The system buttons: the Mac's own shortcuts, sent as the keys you'd press for them, so
/// the host needs nothing new. (word, symbol, action)
const SYSTEM: [(&str, &str, Action); 6] = {
    const CMD_SHIFT: Modifiers = Modifiers::COMMAND.union(Modifiers::SHIFT);
    const CTRL_CMD: Modifiers = Modifiers::CONTROL.union(Modifiers::COMMAND);
    [
        ("Screen", "camera.viewfinder", Action::Chord(KeyId::Digit3, CMD_SHIFT)),
        ("Shot", "camera.metering.partial", Action::Chord(KeyId::Digit4, CMD_SHIFT)),
        ("Record", "record.circle", Action::Chord(KeyId::Digit5, CMD_SHIFT)),
        ("Emoji", "face.smiling", Action::Chord(KeyId::Space, CTRL_CMD)),
        ("Lock", "lock", Action::Chord(KeyId::Q, CTRL_CMD)),
        ("Quit…", "xmark.octagon", Action::Chord(KeyId::Esc, Modifiers::COMMAND.union(Modifiers::OPTION))),
    ]
};

/// A tile's buttons in a grid that fits the spot: one row along a wide strip, a column (or
/// two, or a 2×3 block) in the narrow glass between split halves. Of every way to arrange
/// them, the one with the biggest buttons wins; if even the best is smaller than
/// [`SMALLEST`] of a key, as many as fit at that size are shown.
fn buttons(tile: Tile, rect: Rect, pitch: f64) -> Vec<Button> {
    let all: Vec<(&'static str, Option<&'static str>, Action)> = match tile {
        Tile::Empty | Tile::Trackpad => return Vec::new(),
        Tile::TouchBar => TOUCH_BAR.iter().map(|&(k, word)| (word, None, Action::Key(k))).collect(),
        Tile::Gestures => GESTURES.iter().map(|&(w, s, a)| (w, Some(s), a)).collect(),
        Tile::System => SYSTEM.iter().map(|&(w, s, a)| (w, Some(s), a)).collect(),
        Tile::Media => {
            MediaKey::ALL.iter().map(|&k| (media_word(k), Some(media_symbol(k)), Action::Media(k))).collect()
        }
    };
    let Some(g) = grid(all.len(), rect, pitch) else { return Vec::new() };
    all.iter()
        .take(g.cols * g.rows)
        .enumerate()
        .map(|(i, &(label, symbol, action))| {
            let (col, row) = ((i % g.cols) as f64, (i / g.cols) as f64);
            let rect = Rect::new(g.x + col * (g.w + g.gap), g.y + row * (g.h + g.gap), g.w, g.h);
            Button { rect, label, symbol, action }
        })
        .collect()
}

/// `buttons` re-laid as a honeycomb cluster in `rect`, for the Hex style: hexagon buttons in
/// one to three rows, each row half a button along from the last, as big as fit and centred.
/// Like the hex keys (`arrange::honeycomb`), each button's rectangle is the part of its
/// hexagon that's its alone (one cell wide, a row tall: no two overlap), and the app draws the
/// hexagon round it, a sixth of its height above and below.
pub fn cluster(buttons: &[Button], rect: Rect) -> Vec<Button> {
    let n = buttons.len();
    if n == 0 {
        return Vec::new();
    }
    let row = crate::arrange::HEX_ROW;
    // For each number of rows: how wide a cell can be, the rows (and their hexagons' points)
    // fitting top to bottom, and the widest row (half a cell more if rows stagger) across.
    let fit = |rows: usize| {
        let cols = n.div_ceil(rows);
        let across = cols as f64 + if rows > 1 { 0.5 } else { 0.0 };
        let down = rows as f64 * row + row / 3.0;
        ((rect.width / across).min(rect.height / down), rows, cols)
    };
    let (w, rows, cols) = (1..=3.min(n)).map(fit).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, 1, n));
    if w <= 0.0 {
        return Vec::new();
    }
    let h = w * row;
    let top = rect.mid_y() - h * rows as f64 / 2.0;
    buttons
        .chunks(cols)
        .enumerate()
        .flat_map(|(r, chunk)| {
            let along = if r % 2 == 1 { w / 2.0 } else { 0.0 };
            let left = rect.mid_x() - (cols as f64 + if rows > 1 { 0.5 } else { 0.0 }) * w / 2.0 + along;
            let y = top + r as f64 * h;
            chunk.iter().enumerate().map(move |(c, b)| Button { rect: Rect::new(left + c as f64 * w, y, w, h), ..*b })
        })
        .collect()
}

/// A media key's word on its cap.
fn media_word(k: MediaKey) -> &'static str {
    match k {
        MediaKey::BrightnessDown => "dim",
        MediaKey::BrightnessUp => "bright",
        MediaKey::Apps => "apps",
        MediaKey::Previous => "back",
        MediaKey::PlayPause => "play",
        MediaKey::Next => "next",
        MediaKey::Mute => "mute",
        MediaKey::VolumeDown => "quieter",
        MediaKey::VolumeUp => "louder",
    }
}

/// The SF Symbol a Mac's own top row shows for it.
fn media_symbol(k: MediaKey) -> &'static str {
    match k {
        MediaKey::BrightnessDown => "sun.min",
        MediaKey::BrightnessUp => "sun.max",
        MediaKey::Apps => "square.grid.3x3",
        MediaKey::Previous => "backward.fill",
        MediaKey::PlayPause => "playpause.fill",
        MediaKey::Next => "forward.fill",
        MediaKey::Mute => "speaker.slash.fill",
        MediaKey::VolumeDown => "speaker.wave.1.fill",
        MediaKey::VolumeUp => "speaker.wave.3.fill",
    }
}

/// Buttons are never smaller than this share of a key either way.
const SMALLEST: f64 = 0.55;

/// A grid of buttons: where its first button sits, each button's size, and the gap.
#[derive(Debug, Clone, Copy)]
struct Grid {
    cols: usize,
    rows: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    gap: f64,
}

impl Grid {
    /// The whole block, end margins included.
    fn block(&self, end: f64) -> Rect {
        let (w, h) = (self.cols as f64, self.rows as f64);
        Rect::new(
            self.x - end,
            self.y - end,
            w * self.w + (w - 1.0) * self.gap + 2.0 * end,
            h * self.h + (h - 1.0) * self.gap + 2.0 * end,
        )
    }
}

/// Glass at a grid's edges, as the keys have, in keys.
const END: f64 = 0.2;

/// The best grid for `n` buttons in `rect`, centred, or `None` if not even one fits.
fn grid(n: usize, rect: Rect, pitch: f64) -> Option<Grid> {
    let gap = pitch * 0.12;
    // Glass at the ends of the long side (the spot's own margin covers the other).
    let end = pitch * END;
    let inner = if rect.width >= rect.height { rect.inset(end, 0.0) } else { rect.inset(0.0, end) };
    // Buttons at most a key tall and a key and a half wide.
    let cell = |cols: usize, rows: usize| {
        let (c, r) = (cols as f64, rows as f64);
        (((inner.width - gap * (c - 1.0)) / c).min(pitch * 1.5), ((inner.height - gap * (r - 1.0)) / r).min(pitch))
    };
    // (Never under the rules' smallest button, however small the keys: `rules::SMALLEST_BUTTON`.)
    let small = (pitch * SMALLEST).max(crate::rules::SMALLEST_BUTTON);
    // Every shape that holds all `n`; the biggest buttons (by their smaller side) win, and
    // between two as big, the smaller block (more glass left for the trackpad).
    let block = |cols: usize, rows: usize, (w, h): (f64, f64)| (cols as f64 * (w + gap)) * (rows as f64 * (h + gap));
    let best = (1..=n)
        .map(|cols| (cols, n.div_ceil(cols)))
        .map(|(cols, rows)| (cols, rows, cell(cols, rows)))
        .filter(|&(_, _, (w, h))| w >= small && h >= small)
        .max_by(|a, b| {
            let size = |x: &(usize, usize, (f64, f64))| (x.2.0.min(x.2.1) * 100.0).round();
            size(a).total_cmp(&size(b)).then(block(b.0, b.1, b.2).total_cmp(&block(a.0, a.1, a.2)))
        });
    // None holds them all: as many as fit at the smallest size, along the long side.
    let (cols, rows, (w, h)) = best.or_else(|| {
        let fit = |len: f64| ((len + gap) / (small + gap)).floor().max(0.0) as usize;
        let (cols, rows) = (fit(inner.width).min(n), fit(inner.height));
        let (cols, rows) = if inner.width >= inner.height { (cols, rows.min(1)) } else { (cols.min(1), rows.min(n)) };
        (cols > 0 && rows > 0).then(|| (cols, rows, cell(cols, rows)))
    })?;
    let (c, r) = (cols as f64, rows as f64);
    let (bw, bh) = (c * w + (c - 1.0) * gap, r * h + (r - 1.0) * gap);
    let (x, y) = (inner.mid_x() - bw / 2.0, inner.mid_y() - bh / 2.0);
    Some(Grid { cols, rows, x, y, w, h, gap })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(x: f64, y: f64, side: Side) -> PlacedKey {
        PlacedKey { key: KeyId::A, side, rect: Rect::new(x, y, 40.0, 40.0), angle: 0.0 }
    }

    #[test]
    fn spots_are_the_glass_round_the_keys() {
        // Two halves on a 800 x 400 area, with room above, below and between.
        let keys = [key(100.0, 150.0, Side::Left), key(140.0, 190.0, Side::Left), key(600.0, 150.0, Side::Right)];
        let area = Rect::new(0.0, 0.0, 800.0, 400.0);
        let found = spots(&keys, area, 10.0, 30.0);
        let names: Vec<Spot> = found.iter().map(|s| s.0).collect();
        assert_eq!(names, vec![Spot::Above, Spot::Below, Spot::Left, Spot::Right, Spot::Between]);
        for (_, r) in &found {
            assert!(keys.iter().all(|k| !k.rect.intersects(r)), "a spot is on a key");
        }
    }

    #[test]
    fn tiles_fill_spots_and_their_buttons_stay_inside() {
        let strip = Rect::new(0.0, 0.0, 800.0, 50.0);
        let column = Rect::new(0.0, 60.0, 60.0, 300.0);
        let spots = [(Spot::Above, strip), (Spot::Between, column)];
        let chosen = Tiles::default().with(Spot::Above, Some(Tile::TouchBar)).with(Spot::Between, Some(Tile::Gestures));
        let placed = place(&spots, &chosen, Tile::Trackpad, 50.0, None);
        let bar = &placed[0];
        assert_eq!(bar.tile, Tile::TouchBar);
        assert_eq!(bar.buttons.first().map(|b| b.action), Some(Action::Key(KeyId::Esc)));
        let gestures = &placed[1];
        assert!(!gestures.buttons.is_empty() && gestures.buttons.len() <= GESTURES.len());
        for t in &placed {
            for (i, b) in t.buttons.iter().enumerate() {
                assert!(t.rect.contains_rect(&b.rect), "{:?} sticks out of its spot", b.label);
                assert!(t.buttons[i + 1..].iter().all(|o| !o.rect.intersects(&b.rect)));
            }
        }
        // In a deep spot the strip sits against the keys and the rest stays the default.
        let deep = [(Spot::Above, Rect::new(0.0, 0.0, 800.0, 300.0))];
        let split = place(&deep, &chosen, Tile::Trackpad, 50.0, None);
        assert_eq!(split.len(), 2);
        assert!(split[0].tile == Tile::TouchBar && (split[0].rect.max_y() - 300.0).abs() < 1e-9);
        assert!(split[0].rect.height < 100.0 && split[1].tile == Tile::Trackpad && split[1].rect.height > 200.0);
        // Unchosen spots get the default; a trackpad has no buttons.
        let plain = place(&spots, &Tiles::default(), Tile::Trackpad, 50.0, None);
        assert!(plain.iter().all(|t| t.tile == Tile::Trackpad && t.buttons.is_empty()));
    }

    #[test]
    fn between_the_halves_buttons_make_a_block_with_trackpad_below() {
        // A column two keys wide: the gesture keys as a 2 x 3 block at the top, the rest a
        // trackpad; and all of esc to F12 fit, in two columns.
        let column = [(Spot::Between, Rect::new(0.0, 0.0, 110.0, 400.0))];
        let gestures = Tiles::default().with(Spot::Between, Some(Tile::Gestures));
        let placed = place(&column, &gestures, Tile::Trackpad, 50.0, None);
        assert_eq!(placed.len(), 2);
        let (block, pad) = (&placed[0], &placed[1]);
        assert_eq!(block.buttons.len(), 6);
        let cols = block.buttons.iter().filter(|b| (b.rect.y - block.buttons[0].rect.y).abs() < 1e-9).count();
        assert_eq!(cols, 2, "two across, three down");
        assert!(pad.tile == Tile::Trackpad && pad.rect.y >= block.rect.max_y() - 1e-9 && pad.rect.height > 150.0);
        let bar = Tiles::default().with(Spot::Between, Some(Tile::TouchBar));
        let keys = &place(&column, &bar, Tile::Trackpad, 50.0, None)[0];
        assert_eq!(keys.buttons.len(), TOUCH_BAR.len(), "esc to F12, none dropped");
    }

    #[test]
    fn a_spot_stacks_pieces_and_the_last_ones_drop_off_first() {
        // Between the halves: gesture keys, then a square of trackpad, then the touch bar.
        let column = [(Spot::Between, Rect::new(0.0, 0.0, 110.0, 500.0))];
        let stack = [Some(Tile::Gestures), Some(Tile::Trackpad), Some(Tile::TouchBar)];
        let chosen = Tiles::default().with_stack(Spot::Between, stack);
        let placed = place(&column, &chosen, Tile::Empty, 50.0, None);
        let order: Vec<Tile> = placed.iter().map(|t| t.tile).collect();
        assert_eq!(&order[..3], &[Tile::Gestures, Tile::Trackpad, Tile::TouchBar]);
        let pad = placed[1].rect;
        assert!((pad.width - pad.height).abs() < 1e-9, "a square of trackpad");
        for w in placed.windows(2) {
            assert!(w[1].rect.y >= w[0].rect.max_y() - 1e-9, "stacked top to bottom, not overlapping");
        }
        // Shorter: the touch bar (last) drops off; the gesture keys (first) stay.
        let short = [(Spot::Between, Rect::new(0.0, 0.0, 110.0, 260.0))];
        let placed = place(&short, &chosen, Tile::Empty, 50.0, None);
        assert_eq!(placed[0].tile, Tile::Gestures);
        assert!(placed.iter().all(|t| t.tile != Tile::TouchBar));
    }

    #[test]
    fn a_row_toggles_on_above_the_keys_and_off_from_anywhere() {
        let t = Tiles::default().with(Spot::Below, Some(Tile::Gestures));
        let on = t.with_row(Tile::Media, true);
        assert_eq!(on.above, [Some(Tile::Media), None, None], "nearest the keys, above");
        assert_eq!(on.with_row(Tile::Media, true), on, "on twice is on");
        // Off takes it out wherever it is, and what followed it moves up.
        let stacked =
            Tiles::default().with_stack(Spot::Above, [Some(Tile::TouchBar), Some(Tile::Media), Some(Tile::Trackpad)]);
        assert_eq!(stacked.with_row(Tile::TouchBar, false).above, [Some(Tile::Media), Some(Tile::Trackpad), None]);
        assert_eq!(on.with_row(Tile::Gestures, false).below, [None, None, None]);
        assert!(!on.with_row(Tile::Gestures, false).has(Tile::Gestures));
        // A full stack loses its last piece to make room.
        let full = stacked.with_row(Tile::Gestures, true);
        assert_eq!(full.above, [Some(Tile::Gestures), Some(Tile::TouchBar), Some(Tile::Media)]);
    }

    #[test]
    fn the_system_row_sends_the_macs_own_shortcuts() {
        let rect = Rect::new(0.0, 0.0, 900.0, 60.0);
        let placed =
            place(&[(Spot::Above, rect)], &Tiles::default().with_row(Tile::System, true), Tile::Trackpad, 50.0, None);
        let actions: Vec<Action> = placed[0].buttons.iter().map(|b| b.action).collect();
        let cmd_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let ctrl_cmd = Modifiers::CONTROL | Modifiers::COMMAND;
        assert_eq!(
            actions,
            [
                Action::Chord(KeyId::Digit3, cmd_shift),
                Action::Chord(KeyId::Digit4, cmd_shift),
                Action::Chord(KeyId::Digit5, cmd_shift),
                Action::Chord(KeyId::Space, ctrl_cmd),
                Action::Chord(KeyId::Q, ctrl_cmd),
                Action::Chord(KeyId::Esc, Modifiers::COMMAND | Modifiers::OPTION),
            ],
            "a whole screenshot, a part, recording, emoji, lock, force quit"
        );
    }

    #[test]
    fn the_media_row_holds_a_laptops_top_row() {
        let rect = Rect::new(0.0, 0.0, 900.0, 60.0);
        let placed =
            place(&[(Spot::Above, rect)], &Tiles::default().with_row(Tile::Media, true), Tile::Trackpad, 50.0, None);
        let actions: Vec<_> = placed[0].buttons.iter().map(|b| b.action).collect();
        assert_eq!(actions, MediaKey::ALL.map(Action::Media));
    }

    #[test]
    fn a_short_strip_shows_as_many_buttons_as_fit() {
        let narrow = [(Spot::Above, Rect::new(0.0, 0.0, 200.0, 40.0))];
        let chosen = Tiles::default().with(Spot::Above, Some(Tile::TouchBar));
        let bar = &place(&narrow, &chosen, Tile::Empty, 50.0, None)[0];
        assert!(bar.buttons.len() < TOUCH_BAR.len() && !bar.buttons.is_empty());
        assert!(bar.buttons.iter().all(|b| b.rect.width >= 50.0 * SMALLEST - 1e-9));
    }
}
