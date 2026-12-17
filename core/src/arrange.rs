//! Your own arrangement of a board: move it, make it smaller, split the halves apart or join
//! them into one block, and turn the dedicated trackpad areas on or off.
//!
//! [`layout`](crate::layout::layout) places the keys as the board file says. [`arrange`] then
//! takes that layout and the person's [`Arrangement`] and returns a new layout, in four steps:
//!
//! 1. **Split or join.** With `gap` set, the two halves move to sit that many key widths
//!    apart, centred where the board was (`0` joins them into one block). On an open Duo the
//!    hinge decides, so `gap` is ignored there.
//! 2. **Size.** Every key shrinks towards the board's centre by `scale` (between
//!    [`MIN_SCALE`] and 1: the board file's size is already the biggest that fits).
//! 3. **Move.** The board moves by (`dx`, `dy`) points, then is nudged back if that took any
//!    key off the usable area.
//! 4. **Trackpad areas.** With the trackpad on, every strip of glass left round the keys
//!    (above, below, to each side, between split halves) is a dedicated trackpad area, kept a
//!    little away from the keys so a tap that just misses a key still types it.
//!
//! The default arrangement changes no key: it only works out the trackpad areas. Pure, like
//! the layout engine: same inputs, same output.

use crate::dsl::Side;
use crate::geometry::{Point, Rect};
use crate::layout::{Layout, MIN_TRACKPAD, PlacedKey};

/// The smallest a board may be made, as a share of its full size.
pub const MIN_SCALE: f64 = 0.5;
/// Space between the keys and a trackpad area, in key widths: wider than the reach of a tap
/// that just missed a key (`Layout::zone_at`), so those still type.
pub const TRACKPAD_MARGIN: f64 = 0.25;

/// How the person arranged the board. Saved per posture by the app.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrangement {
    /// Size, from [`MIN_SCALE`] to 1 (the board file's size).
    pub scale: f64,
    /// Moved this far, points.
    pub dx: f64,
    pub dy: f64,
    /// Key widths between the halves: `None` as the board file has it, `Some(0.0)` joined.
    pub gap: Option<f64>,
    /// Dedicated trackpad areas round the keys: `None` as the board file has it.
    pub trackpad: Option<bool>,
    /// Keys narrower (below 1) or back to full width, on top of `scale`: `None` is 1. On the
    /// open Duo, where the halves can't move apart across the hinge, this is what G+H changes.
    pub width: Option<f64>,
}

impl Default for Arrangement {
    fn default() -> Self {
        Arrangement { scale: 1.0, dx: 0.0, dy: 0.0, gap: None, trackpad: None, width: None }
    }
}

/// Applies `a` to a layout. `area` is the usable screen (below the top bar); `board_has_trackpad`
/// is the board file's own choice, used when `a.trackpad` is `None`.
pub fn arrange(l: &Layout, area: Rect, board_has_trackpad: bool, a: &Arrangement) -> Layout {
    let scale = a.scale.clamp(MIN_SCALE, 1.0);
    let pitch = l.pitch * scale;

    // 1. Split or join (not across a hinge: the halves stay on their panels).
    let panel_hinge = l.hinge.is_some_and(|h| h.height > h.width);
    let keys = match a.gap {
        Some(gap) if !panel_hinge => regap(&l.keys, gap.max(0.0) * l.pitch),
        _ => l.keys.clone(),
    };

    // 2. Size, about the board's centre; across a hinge, each half about its hinge edge, so
    //    it stays hugging the hinge rather than sliding onto it.
    let width = a.width.unwrap_or(1.0).clamp(MIN_SCALE, (1.0 / scale).max(MIN_SCALE));
    let all = bounds(&keys).unwrap_or_default();
    let side = |s| bounds_of(keys.iter().filter(|k| k.side == s));
    let pivot = |s: Side| match (panel_hinge, s, side(s)) {
        (true, Side::Left, Some(half)) => Point::new(half.max_x(), all.mid_y()),
        (true, Side::Right, Some(half)) => Point::new(half.x, all.mid_y()),
        _ => Point::new(all.mid_x(), all.mid_y()),
    };
    let keys: Vec<PlacedKey> =
        keys.iter().map(|k| PlacedKey { rect: scaled(k.rect, pivot(k.side), scale * width, scale), ..*k }).collect();

    // 3. Move, then keep every key on the usable area.
    let moved = shift(&keys, a.dx, a.dy);
    let keys = match bounds(&moved) {
        Some(b) => shift(
            &moved,
            back_inside(b.x, b.width, area.x, area.width),
            back_inside(b.y, b.height, area.y, area.height),
        ),
        None => moved,
    };

    // 4. Trackpad areas in the glass left over.
    let board = bounds(&keys).unwrap_or_default();
    let trackpad =
        if a.trackpad.unwrap_or(board_has_trackpad) { free_strips(&keys, board, area, pitch) } else { Vec::new() };

    Layout {
        clear: !keys.iter().any(|k| l.avoided.iter().any(|r| k.rect.intersects(r))),
        pitch,
        row_height: l.row_height * scale,
        board,
        trackpad,
        keys,
        ..l.clone()
    }
}

/// Key widths between the halves as laid out now; `None` for a board in one block.
pub fn halves_gap(l: &Layout) -> Option<f64> {
    let side = |s| bounds_of(l.keys.iter().filter(|k| k.side == s));
    let (left, right) = (side(Side::Left)?, side(Side::Right)?);
    Some(((right.x - left.max_x()) / l.pitch).max(0.0))
}

/// The halves `gap` points apart, centred where the whole board was.
fn regap(keys: &[PlacedKey], gap: f64) -> Vec<PlacedKey> {
    let side = |s| bounds_of(keys.iter().filter(|k| k.side == s));
    let (Some(left), Some(right), Some(all)) = (side(Side::Left), side(Side::Right), bounds(keys)) else {
        return keys.to_vec(); // one half: nothing to split
    };
    let start = all.mid_x() - (left.width + gap + right.width) / 2.0;
    let (to_left, to_right) = (start - left.x, start + left.width + gap - right.x);
    keys.iter()
        .map(|k| {
            let dx = if k.side == Side::Left { to_left } else { to_right };
            PlacedKey { rect: Rect { x: k.rect.x + dx, ..k.rect }, ..*k }
        })
        .collect()
}

/// `r` scaled towards `c`: by `sx` across, `sy` down.
fn scaled(r: Rect, c: Point, sx: f64, sy: f64) -> Rect {
    if sx == 1.0 && sy == 1.0 {
        return r; // exactly as laid out (no rounding from scaling by one)
    }
    Rect::new(c.x + (r.x - c.x) * sx, c.y + (r.y - c.y) * sy, r.width * sx, r.height * sy)
}

fn shift(keys: &[PlacedKey], dx: f64, dy: f64) -> Vec<PlacedKey> {
    keys.iter().map(|k| PlacedKey { rect: Rect { x: k.rect.x + dx, y: k.rect.y + dy, ..k.rect }, ..*k }).collect()
}

/// How far to move a span (start, length) so it lies within (lo, room). Centred if too big.
fn back_inside(start: f64, length: f64, lo: f64, room: f64) -> f64 {
    if length >= room {
        lo + (room - length) / 2.0 - start
    } else if start < lo {
        lo - start
    } else if start + length > lo + room {
        lo + room - (start + length)
    } else {
        0.0
    }
}

fn bounds(keys: &[PlacedKey]) -> Option<Rect> {
    bounds_of(keys.iter())
}

fn bounds_of<'a>(keys: impl Iterator<Item = &'a PlacedKey>) -> Option<Rect> {
    keys.map(|k| k.rect).reduce(|a, b| a.union(&b))
}

/// The strips of `area` round the keys, a margin away from them: above, below, left, right,
/// and between the halves when they're split far enough apart. Thin slivers are left out.
fn free_strips(keys: &[PlacedKey], board: Rect, area: Rect, pitch: f64) -> Vec<Rect> {
    let m = pitch * TRACKPAD_MARGIN;
    let above = Rect::new(area.x, area.y, area.width, board.y - m - area.y);
    let below = Rect::new(area.x, board.max_y() + m, area.width, area.max_y() - board.max_y() - m);
    let left = Rect::new(area.x, board.y, board.x - m - area.x, board.height);
    let right = Rect::new(board.max_x() + m, board.y, area.max_x() - board.max_x() - m, board.height);
    let side = |s| bounds_of(keys.iter().filter(|k| k.side == s));
    let between = match (side(Side::Left), side(Side::Right)) {
        (Some(l), Some(r)) if r.x - l.max_x() > 2.0 * m => {
            let (top, bottom) = (l.y.min(r.y), l.max_y().max(r.max_y()));
            Some(Rect::new(l.max_x() + m, top, r.x - l.max_x() - 2.0 * m, bottom - top))
        }
        _ => None,
    };
    [above, below, left, right]
        .into_iter()
        .chain(between)
        .filter(|r| r.width >= MIN_TRACKPAD && r.height >= MIN_TRACKPAD)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::Library;
    use crate::geometry::Size;
    use crate::layout::{self, Screen};

    /// The phone-sideways board on an 852 x 393 screen, under a 54 pt bar.
    fn slab() -> (Layout, Rect) {
        let lib = Library::builtin();
        let board = lib.board("iphone-landscape").unwrap();
        let screen = Screen { size: Size::new(852.0, 393.0), points_per_mm: 6.0, hinge: None };
        (layout::layout(board, &screen, &[]), Rect::new(0.0, 54.0, 852.0, 339.0))
    }

    fn side(l: &Layout, s: Side) -> Rect {
        bounds_of(l.keys.iter().filter(|k| k.side == s)).unwrap()
    }

    #[test]
    fn the_default_arrangement_moves_no_key() {
        let (l, area) = slab();
        let a = arrange(&l, area, true, &Arrangement::default());
        assert_eq!(a.keys, l.keys);
        assert_eq!(a.pitch, l.pitch);
        assert!(!a.trackpad.is_empty());
    }

    #[test]
    fn the_gap_between_the_halves_is_measured_in_keys() {
        let (l, area) = slab();
        let joined = arrange(&l, area, true, &Arrangement { gap: Some(0.0), ..Arrangement::default() });
        let split = arrange(&l, area, true, &Arrangement { gap: Some(2.0), ..Arrangement::default() });
        assert!(halves_gap(&joined).unwrap() < 1e-6);
        assert!((halves_gap(&split).unwrap() - 2.0).abs() < 1e-6);
    }

    /// The Duo opened flat: the split board, a half each side of the hinge.
    fn duo_open() -> (Layout, Rect) {
        let lib = Library::builtin();
        let hinge = Rect::new(418.0, 0.0, 24.0, 420.0);
        let screen = Screen { size: Size::new(860.0, 420.0), points_per_mm: 6.0, hinge: Some(hinge) };
        (layout::layout(lib.board("split").unwrap(), &screen, &[]), Rect::new(0.0, 54.0, 860.0, 366.0))
    }

    #[test]
    fn on_the_open_duo_narrower_or_smaller_halves_keep_hugging_the_hinge() {
        let (l, area) = duo_open();
        let (left, right) = (side(&l, Side::Left), side(&l, Side::Right));
        for a in [
            Arrangement { width: Some(0.7), ..Arrangement::default() },
            Arrangement { scale: 0.7, ..Arrangement::default() },
        ] {
            let n = arrange(&l, area, true, &a);
            let (nl, nr) = (side(&n, Side::Left), side(&n, Side::Right));
            assert!((nl.max_x() - left.max_x()).abs() < 1e-6 && (nr.x - right.x).abs() < 1e-6, "{a:?}");
            assert!(nl.width < left.width * 0.75 && nr.width < right.width * 0.75, "{a:?}");
        }
        let narrow = arrange(&l, area, true, &Arrangement { width: Some(0.7), ..Arrangement::default() });
        assert_eq!(side(&narrow, Side::Left).height, left.height, "width alone leaves the height");
    }

    #[test]
    fn joined_halves_touch_and_stay_centred() {
        let (l, area) = slab();
        let a = arrange(&l, area, true, &Arrangement { gap: Some(0.0), ..Arrangement::default() });
        let (left, right) = (side(&a, Side::Left), side(&a, Side::Right));
        assert!((right.x - left.max_x()).abs() < 1e-6, "no gap");
        assert!((a.board.mid_x() - l.board.mid_x()).abs() < 1e-6, "still centred");
        // Split again, two keys apart.
        let s = arrange(&l, area, true, &Arrangement { gap: Some(2.0), ..Arrangement::default() });
        let gap = side(&s, Side::Right).x - side(&s, Side::Left).max_x();
        assert!((gap - 2.0 * l.pitch).abs() < 1e-6);
        assert!(
            s.trackpad.iter().any(|t| t.x > side(&s, Side::Left).max_x() && t.max_x() < side(&s, Side::Right).x),
            "a trackpad between"
        );
    }

    #[test]
    fn smaller_boards_shrink_about_their_centre_and_never_below_half() {
        let (l, area) = slab();
        let a = arrange(&l, area, true, &Arrangement { scale: 0.7, ..Arrangement::default() });
        assert!((a.pitch - l.pitch * 0.7).abs() < 1e-9);
        assert!((a.board.mid_x() - l.board.mid_x()).abs() < 1e-6 && (a.board.mid_y() - l.board.mid_y()).abs() < 1e-6);
        let tiny = arrange(&l, area, true, &Arrangement { scale: 0.1, ..Arrangement::default() });
        assert!((tiny.pitch - l.pitch * MIN_SCALE).abs() < 1e-9);
    }

    #[test]
    fn a_moved_board_stays_on_the_usable_area() {
        let (l, area) = slab();
        let a =
            arrange(&l, area, true, &Arrangement { scale: 0.6, dx: -5000.0, dy: -5000.0, ..Arrangement::default() });
        assert!(a.board.x >= area.x - 1e-6 && a.board.y >= area.y - 1e-6, "{:?}", a.board);
        let b = arrange(&l, area, true, &Arrangement { scale: 0.6, dy: 40.0, ..Arrangement::default() });
        assert!(b.board.max_y() <= area.max_y() + 1e-6);
    }

    #[test]
    fn trackpad_areas_keep_off_the_keys_and_can_be_turned_off() {
        let (l, area) = slab();
        let a = arrange(&l, area, true, &Arrangement { scale: 0.6, gap: Some(3.0), ..Arrangement::default() });
        for t in &a.trackpad {
            assert!(!a.keys.iter().any(|k| k.rect.inset(-a.pitch * 0.2, -a.pitch * 0.2).intersects(t)), "{t:?}");
            assert!(area.contains_rect(t));
        }
        let off = arrange(&l, area, true, &Arrangement { trackpad: Some(false), ..Arrangement::default() });
        assert!(off.trackpad.is_empty());
        // A board without a trackpad (duo-thumbs) has none unless asked for.
        assert!(arrange(&l, area, false, &Arrangement::default()).trackpad.is_empty());
    }
}
