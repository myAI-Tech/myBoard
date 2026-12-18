//! Handles: resize the board straight from the keys, without opening Arrange.
//!
//! Hold **G and H** together and pull them apart (or push them together) to split or join the
//! halves; on the open Duo, where the hinge keeps the halves where they are, the same drag makes
//! the keys wider or narrower. Hold **1 and 0** together and drag up or down to make the keys taller or shorter.
//! Holding both keys of a pair for [`HOLD`] seconds turns them into handles: the two keys are
//! let go (each was typed once, as any key press is), and from then on those two fingers only
//! arrange the board until they lift.
//!
//! Pure functions: `pair_held` spots the hold, `drag` turns the fingers' travel into an
//! [`Arrangement`]. The bridge (`ffi/src/keyboard.rs`) keeps the state between touches.

use crate::arrange::Arrangement;
use crate::geometry::Point;
use crate::keys::KeyId;

/// Seconds both keys must be held. Shorter than a held key's repeat delay (0.45 s), so a
/// handle never starts repeating its letter; far longer than two keys overlap in typing.
pub const HOLD: f64 = 0.4;
/// How far, points, a finger may wander during the hold and still count as holding still.
pub const STILL: f64 = 12.0;

/// Which pair is held, and what it changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    /// G and H: the gap between the halves (pull apart to split, push together to join).
    Split,
    /// 1 and 0: the keys' height (drag up for taller, down for shorter).
    Size,
}

impl Handle {
    /// The left and right key of the pair.
    pub fn keys(self) -> (KeyId, KeyId) {
        match self {
            Handle::Split => (KeyId::G, KeyId::H),
            Handle::Size => (KeyId::Digit1, KeyId::Digit0),
        }
    }
}

/// A key held right now: the touch, the key, when it went down, where it started and is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    pub id: u32,
    pub key: KeyId,
    pub down_at: f64,
    pub start: Point,
    pub last: Point,
}

/// The pair held long enough, if any, with the touch ids of its (left, right) keys.
pub fn pair_held(held: &[Held], now: f64) -> Option<(Handle, u32, u32)> {
    let still = |h: &&Held| now - h.down_at >= HOLD && h.start.distance(h.last) <= STILL;
    let find = |k: KeyId| held.iter().filter(still).find(|h| h.key == k);
    [Handle::Split, Handle::Size].into_iter().find_map(|handle| {
        let (l, r) = handle.keys();
        Some((handle, find(l)?.id, find(r)?.id))
    })
}

/// The keys to draw with a soft accent: both keys of a pair while both are held (so it's
/// clear they're about to become handles), and the pair being dragged.
pub fn accented(pressed: &std::collections::BTreeSet<KeyId>, dragging: Option<Handle>) -> Vec<KeyId> {
    [Handle::Split, Handle::Size]
        .into_iter()
        .filter(|&h| dragging == Some(h) || (pressed.contains(&h.keys().0) && pressed.contains(&h.keys().1)))
        .flat_map(|h| [h.keys().0, h.keys().1])
        .collect()
}

/// Where the handles started, and the board then.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grab {
    pub handle: Handle,
    /// The left and right fingers where the hold ended.
    pub left: Point,
    pub right: Point,
    /// The arrangement then, with `gap` filled in (the gap as laid out, in key widths).
    pub from: Arrangement,
    /// One key width and the board's size then, points.
    pub pitch: f64,
    pub board_width: f64,
    pub board_height: f64,
    /// G+H changes the keys' width instead of the gap (the halves sit either side of a hinge).
    pub widen: bool,
}

/// The arrangement with the fingers now at `left` and `right`.
pub fn drag(g: &Grab, left: Point, right: Point) -> Arrangement {
    match g.handle {
        Handle::Split => {
            // Each finger moving outwards widens the gap (or the board) by as much.
            let wider = (right.x - g.right.x) - (left.x - g.left.x);
            if g.widen {
                let width = g.from.width.unwrap_or(1.0) * (g.board_width + wider) / g.board_width.max(1.0);
                return Arrangement { width: Some(width), ..g.from };
            }
            let gap = g.from.gap.unwrap_or(0.0) + wider / g.pitch;
            Arrangement { gap: Some(gap.max(0.0)), ..g.from }
        }
        Handle::Size => {
            // Both fingers up by `rise` points: the keys grow that much taller (the width stays).
            let rise = ((g.left.y - left.y) + (g.right.y - right.y)) / 2.0;
            let height = g.from.height.unwrap_or(1.0) * (g.board_height + rise) / g.board_height.max(1.0);
            Arrangement { height: Some(height), ..g.from }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(id: u32, key: KeyId, down_at: f64, x: f64) -> Held {
        let p = Point::new(x, 100.0);
        Held { id, key, down_at, start: p, last: p }
    }

    #[test]
    fn both_keys_of_a_pair_held_still_make_handles() {
        let keys = [held(1, KeyId::G, 0.0, 100.0), held(2, KeyId::H, 0.05, 160.0)];
        assert_eq!(pair_held(&keys, 0.3), None, "not held long enough");
        assert_eq!(pair_held(&keys, 0.5), Some((Handle::Split, 1, 2)));
        assert_eq!(pair_held(&keys[..1], 2.0), None, "one key alone is just a held key");
        let sizing = [held(7, KeyId::Digit0, 0.0, 400.0), held(8, KeyId::Digit1, 0.0, 10.0)];
        assert_eq!(pair_held(&sizing, 0.5), Some((Handle::Size, 8, 7)), "left key first");
    }

    #[test]
    fn a_finger_that_wandered_is_not_holding_still() {
        let mut g = held(1, KeyId::G, 0.0, 100.0);
        g.last.x += STILL + 1.0;
        assert_eq!(pair_held(&[g, held(2, KeyId::H, 0.0, 160.0)], 1.0), None);
    }

    fn grab(handle: Handle) -> Grab {
        Grab {
            handle,
            left: Point::new(100.0, 100.0),
            right: Point::new(160.0, 100.0),
            from: Arrangement { gap: Some(0.0), ..Arrangement::default() },
            pitch: 50.0,
            board_width: 500.0,
            board_height: 250.0,
            widen: false,
        }
    }

    #[test]
    fn pulling_g_and_h_apart_splits_and_pushing_back_joins() {
        let g = grab(Handle::Split);
        let apart = drag(&g, Point::new(75.0, 100.0), Point::new(185.0, 100.0));
        assert_eq!(apart.gap, Some(1.0), "50 points wider: one key width");
        let together = drag(&g, Point::new(130.0, 100.0), Point::new(130.0, 100.0));
        assert_eq!(together.gap, Some(0.0), "never less than joined");
        assert_eq!(apart.scale, 1.0, "splitting leaves the size alone");
    }

    #[test]
    fn across_a_hinge_g_and_h_change_the_width_instead() {
        let g = Grab { widen: true, ..grab(Handle::Split) };
        let narrower = drag(&g, Point::new(150.0, 100.0), Point::new(110.0, 100.0));
        assert_eq!(narrower.width, Some(0.8), "100 points narrower on a 500-point board");
        assert_eq!(narrower.gap, g.from.gap, "the gap stays");
    }

    #[test]
    fn dragging_1_and_0_down_makes_keys_shorter_and_up_taller() {
        let g = Grab { from: Arrangement { height: Some(0.8), ..Arrangement::default() }, ..grab(Handle::Size) };
        let down = drag(&g, Point::new(100.0, 150.0), Point::new(160.0, 150.0));
        assert!((down.height.unwrap() - 0.8 * 200.0 / 250.0).abs() < 1e-9);
        let up = drag(&g, Point::new(100.0, 50.0), Point::new(160.0, 50.0));
        assert!(up.height.unwrap() > 0.8, "taller (the core stops it at the glass's edges)");
        assert_eq!((up.gap, up.scale, up.width), (g.from.gap, g.from.scale, g.from.width), "only the height");
    }

    #[test]
    fn a_held_pair_and_a_dragged_pair_are_accented_and_lone_keys_are_not() {
        use std::collections::BTreeSet;
        let held = |keys: &[KeyId]| keys.iter().copied().collect::<BTreeSet<_>>();
        assert!(accented(&held(&[KeyId::G]), None).is_empty());
        assert_eq!(accented(&held(&[KeyId::G, KeyId::H, KeyId::A]), None), vec![KeyId::G, KeyId::H]);
        assert_eq!(accented(&held(&[]), Some(Handle::Size)), vec![KeyId::Digit1, KeyId::Digit0]);
    }
}
