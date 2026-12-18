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
use crate::protocol::Direction;

/// Where on the free glass a tile can go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Spot {
    Above,
    Below,
    Left,
    Right,
    Between,
}

/// What a spot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tile {
    Empty,
    Trackpad,
    TouchBar,
    Gestures,
}

impl Tile {
    /// Every tile, in the order Arrange offers them.
    pub const ALL: [Tile; 4] = [Tile::Trackpad, Tile::TouchBar, Tile::Gestures, Tile::Empty];

    /// Part of the Pro unlock. None of these yet; macros and machine info will be.
    pub fn is_pro(self) -> bool {
        false
    }
}

/// The tile chosen for each spot; `None` means the default (a trackpad, if the board has
/// trackpad areas turned on). Plain fields, so an arrangement stays a small `Copy` value.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Tiles {
    pub above: Option<Tile>,
    pub below: Option<Tile>,
    pub left: Option<Tile>,
    pub right: Option<Tile>,
    pub between: Option<Tile>,
}

impl Tiles {
    pub fn get(&self, s: Spot) -> Option<Tile> {
        match s {
            Spot::Above => self.above,
            Spot::Below => self.below,
            Spot::Left => self.left,
            Spot::Right => self.right,
            Spot::Between => self.between,
        }
    }

    /// The same, with `s` set to `t`.
    pub fn with(self, s: Spot, t: Option<Tile>) -> Tiles {
        match s {
            Spot::Above => Tiles { above: t, ..self },
            Spot::Below => Tiles { below: t, ..self },
            Spot::Left => Tiles { left: t, ..self },
            Spot::Right => Tiles { right: t, ..self },
            Spot::Between => Tiles { between: t, ..self },
        }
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
/// closed Duo's camera menu ring), each piece stops short of it: the strip is cut first, so
/// a ring far from the keys never shortens the row of buttons.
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
    spots
        .iter()
        .flat_map(|&(spot, rect)| {
            let tile = chosen.get(spot).unwrap_or(default);
            let has_buttons = matches!(tile, Tile::TouchBar | Tile::Gestures);
            // Split a deep spot: the strip by the keys, the rest left over.
            let (near, rest) = match spot {
                _ if !has_buttons => (rect, None),
                Spot::Above if rect.height > strip * 2.0 => (
                    Rect::new(rect.x, rect.max_y() - strip, rect.width, strip),
                    Some(Rect::new(rect.x, rect.y, rect.width, rect.height - strip)),
                ),
                Spot::Below if rect.height > strip * 2.0 => (
                    Rect::new(rect.x, rect.y, rect.width, strip),
                    Some(Rect::new(rect.x, rect.y + strip, rect.width, rect.height - strip)),
                ),
                Spot::Left if rect.width > strip * 2.0 => (
                    Rect::new(rect.max_x() - strip, rect.y, strip, rect.height),
                    Some(Rect::new(rect.x, rect.y, rect.width - strip, rect.height)),
                ),
                Spot::Right if rect.width > strip * 2.0 => (
                    Rect::new(rect.x, rect.y, strip, rect.height),
                    Some(Rect::new(rect.x + strip, rect.y, rect.width - strip, rect.height)),
                ),
                // Between the halves, the buttons' own block at the top; below it, the default
                // (a square of trackpad under the gesture keys, say).
                Spot::Between => match grid(count(tile), rect, pitch) {
                    Some(g) if g.block(pitch * END).height < rect.height - pitch * 1.5 => {
                        let top = Rect::new(rect.x, rect.y, rect.width, g.block(pitch * END).height);
                        (top, Some(Rect::new(rect.x, top.max_y(), rect.width, rect.max_y() - top.max_y())))
                    }
                    _ => (rect, None),
                },
                _ => (rect, None),
            };
            let main = clear(near).map(|r| PlacedTile { spot, tile, rect: r, buttons: buttons(tile, r, pitch) });
            let leftover = rest.and_then(clear).map(|r| PlacedTile {
                spot,
                tile: default,
                rect: r,
                buttons: buttons(default, r, pitch),
            });
            main.into_iter().chain(leftover)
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

/// How many buttons a tile has.
fn count(tile: Tile) -> usize {
    match tile {
        Tile::Empty | Tile::Trackpad => 0,
        Tile::TouchBar => TOUCH_BAR.len(),
        Tile::Gestures => GESTURES.len(),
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

/// A tile's buttons in a grid that fits the spot: one row along a wide strip, a column (or
/// two, or a 2×3 block) in the narrow glass between split halves. Of every way to arrange
/// them, the one with the biggest buttons wins; if even the best is smaller than
/// [`SMALLEST`] of a key, as many as fit at that size are shown.
fn buttons(tile: Tile, rect: Rect, pitch: f64) -> Vec<Button> {
    let all: Vec<(&'static str, Option<&'static str>, Action)> = match tile {
        Tile::Empty | Tile::Trackpad => return Vec::new(),
        Tile::TouchBar => TOUCH_BAR.iter().map(|&(k, word)| (word, None, Action::Key(k))).collect(),
        Tile::Gestures => GESTURES.iter().map(|&(w, s, a)| (w, Some(s), a)).collect(),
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
    let small = pitch * SMALLEST;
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
    fn a_short_strip_shows_as_many_buttons_as_fit() {
        let narrow = [(Spot::Above, Rect::new(0.0, 0.0, 200.0, 40.0))];
        let chosen = Tiles::default().with(Spot::Above, Some(Tile::TouchBar));
        let bar = &place(&narrow, &chosen, Tile::Empty, 50.0, None)[0];
        assert!(bar.buttons.len() < TOUCH_BAR.len() && !bar.buttons.is_empty());
        assert!(bar.buttons.iter().all(|b| b.rect.width >= 50.0 * SMALLEST - 1e-9));
    }
}
