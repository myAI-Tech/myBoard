//! Bubbles: small round helpers floating over the glass, like iOS's AssistiveTouch, for
//! things that are awkward with thumbs on glass.
//!
//! | bubble    | hold it and…                                                             |
//! |-----------|--------------------------------------------------------------------------|
//! | Fingers   | any other finger swiping counts as that many fingers: 3 or 4 for the     |
//! |           | Mac's swipes (Mission Control, desktops), 2 to scroll, and 1 to drag     |
//! |           | (the click held while the finger moves: windows, selections, like the    |
//! |           | Mac's three-finger drag). Slide the held finger up or down on the bubble |
//! |           | to change the count (1 to 5).                                            |
//! | Modifiers | its keys are held (Shift, or Ctrl+Alt…): hold it and tap Delete. A quick |
//! |           | tap locks them on until the next tap, so no holding at all.              |
//!
//! Bubbles go where you put them (dragged in Arrange) and are kept as shares of the glass,
//! so they stay put when the screen turns. They float over the keys and tiles: a touch on a
//! bubble is the bubble's.
//!
//! Pure data and placement; the reducer (`crate::input`) does the holding.

use crate::geometry::{Point, Rect};
use crate::keys::Modifiers;

/// How many bubbles there can be at once (a fixed array keeps an arrangement a small `Copy`
/// value).
pub const MAX_BUBBLES: usize = 3;

/// A bubble's size: its radius, in keys.
const RADIUS: f64 = 0.55;

/// The finger counts the Fingers bubble goes between (1 is drag).
pub const FEWEST_FINGERS: u8 = 1;
pub const MOST_FINGERS: u8 = 5;

/// What a bubble does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BubbleKind {
    /// Other fingers count as several (see the module docs).
    Fingers,
    /// These modifiers are held while it is (or locked, after a tap).
    Mods(Modifiers),
}

/// A bubble and where it is: its middle, as shares (0 to 1) of the glass across and down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bubble {
    pub kind: BubbleKind,
    pub at: Point,
}

/// A bubble on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedBubble {
    pub kind: BubbleKind,
    pub centre: Point,
    pub radius: f64,
}

impl PlacedBubble {
    pub fn contains(&self, p: Point) -> bool {
        p.distance(self.centre) <= self.radius
    }
}

/// The bubbles on `area`, each wholly on the glass. `pitch` is one key.
pub fn place(bubbles: &[Option<Bubble>], area: Rect, pitch: f64) -> Vec<PlacedBubble> {
    let radius = pitch * RADIUS;
    // (max then min, not clamp: clamp stops the app on a NaN.)
    let inside = |v: f64, lo: f64, hi: f64| {
        if hi - lo < 2.0 * radius { (lo + hi) / 2.0 } else { v.max(lo + radius).min(hi - radius) }
    };
    bubbles
        .iter()
        .flatten()
        .map(|b| {
            let (x, y) = (area.x + b.at.x * area.width, area.y + b.at.y * area.height);
            let centre = Point::new(inside(x, area.x, area.max_x()), inside(y, area.y, area.max_y()));
            PlacedBubble { kind: b.kind, centre, radius }
        })
        .collect()
}

/// Where a new bubble goes: down the side of the glass, one under another.
pub fn new_spot(index: usize) -> Point {
    Point::new(0.92, 0.25 + 0.2 * index as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubbles_sit_where_they_were_put_and_stay_on_the_glass() {
        let area = Rect::new(0.0, 100.0, 400.0, 200.0);
        let mid = Bubble { kind: BubbleKind::Fingers, at: Point::new(0.5, 0.5) };
        let off = Bubble { kind: BubbleKind::Mods(Modifiers::SHIFT), at: Point::new(1.5, -1.0) };
        let placed = place(&[Some(mid), None, Some(off)], area, 40.0);
        assert_eq!(placed.len(), 2);
        assert_eq!(placed[0].centre, Point::new(200.0, 200.0));
        let r = placed[1].radius;
        assert_eq!(placed[1].centre, Point::new(400.0 - r, 100.0 + r), "kept wholly on the glass");
        assert!(placed[0].contains(Point::new(210.0, 200.0)) && !placed[0].contains(Point::new(260.0, 200.0)));
    }
}
