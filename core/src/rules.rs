//! The layout rules: what every arranged screen must get right, whatever the board, device,
//! style, rows or drag. One list, checked by one function ([`check`]) that the tests run over
//! every board, screen, style and row choice (and the preview tool draws, `core/examples`).
//!
//! The rules, in order of how badly breaking them hurts:
//!
//! 1. **On the glass.** Every key, button and trackpad is on the screen, a little in from its
//!    edges ([`EDGE`]), and below the top bar.
//! 2. **Clear of the system.** Nothing sits on the glass iOS keeps for itself: the island
//!    round the camera, the clock and battery iOS draws beside it (`Layout.keep_clear`), and
//!    for keys the strip along the bottom edge where a swipe goes home
//!    ([`crate::layout::HOME_EDGE`]).
//! 3. **Once.** Each key is on the screen once (a space bar under each thumb, or a modifier on
//!    each side, is meant twice), and each row of buttons (Touch Bar, media
//!    keys...) is in one place: no esc twice.
//! 4. **Apart.** No two keys overlap, and no key, button or trackpad sits on another.
//! 5. **Big enough to hit.** No key's short side is under [`SMALLEST_KEY`] of the board's
//!    typical key, and no button's under [`SMALLEST_BUTTON`] points.
//! 6. **Keys first.** The keyboard is never squeezed by what's round it: keys are placed first
//!    and the free glass round them is shared out after; and upright, the keyboard is at least
//!    [`KEYS_SHARE`] of the glass's height whenever it isn't made smaller by hand.
//!
//! The control centre follows the same idea in the app (docs/LAYOUT_RULES.md): one place for
//! the menu in each orientation, always beside the camera's column on the closed Duo.

use crate::geometry::Rect;
use crate::layout::{HOME_EDGE, Layout};
use crate::tiles::Tile;
use std::fmt;

/// How far in from the glass's edges everything stays, points.
pub const EDGE: f64 = 4.0;
/// The shortest a key's short side may be, as a share of a key's width: half keys, like a
/// laptop's arrow keys, are allowed; slivers aren't.
pub const SMALLEST_KEY: f64 = 0.45;
/// The shortest a button's short side may be, points.
pub const SMALLEST_BUTTON: f64 = 24.0;
/// Upright, the least share of the glass's height the keyboard takes at full size.
pub const KEYS_SHARE: f64 = 0.22;

/// A rule broken, and by what.
#[derive(Debug, Clone, PartialEq)]
pub enum Broken {
    OffTheGlass(String),
    OnTheSystem(String),
    Twice(String),
    Overlap(String, String),
    TooSmall(String),
    KeysSqueezed(f64),
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Broken::OffTheGlass(what) => write!(f, "1. {what} is off the glass"),
            Broken::OnTheSystem(what) => write!(f, "2. {what} is on the system's glass"),
            Broken::Twice(what) => write!(f, "3. {what} is shown twice"),
            Broken::Overlap(a, b) => write!(f, "4. {a} overlaps {b}"),
            Broken::TooSmall(what) => write!(f, "5. {what} is too small to hit"),
            Broken::KeysSqueezed(share) => write!(f, "6. the keys take only {:.0}% of the height", share * 100.0),
        }
    }
}

/// Every rule `l` breaks on `screen`, with `area` the glass below the top bar. Empty when the
/// layout is right.
pub fn check(l: &Layout, screen: Rect, area: Rect) -> Vec<Broken> {
    let mut broken = Vec::new();
    let glass = area.inset(EDGE, EDGE);
    let tiny = 0.01; // rounding
    let inside = |r: &Rect| glass.inset(-tiny, -tiny).contains_rect(r);
    let system = l.keep_clear.or(l.island);
    let home = screen.max_y() - HOME_EDGE;

    // Everything that takes touches, named, for the rules over all of them.
    let keys: Vec<(String, Rect)> =
        l.keys.iter().map(|k| (format!("key {}", k.key.legend()), turned(k.rect, k.angle))).collect();
    let buttons: Vec<(String, Rect)> =
        l.tiles.iter().flat_map(|t| t.buttons.iter().map(|b| (format!("button {}", b.label), b.rect))).collect();
    let pads: Vec<(String, Rect)> = l.trackpad.iter().map(|r| ("a trackpad".to_string(), *r)).collect();

    // 1, 2
    for (name, r) in keys.iter().chain(&buttons) {
        if !inside(r) {
            broken.push(Broken::OffTheGlass(name.clone()));
        }
        if system.is_some_and(|s| s.inset(tiny, tiny).intersects(r)) {
            broken.push(Broken::OnTheSystem(name.clone()));
        }
    }
    for (name, r) in &keys {
        if r.max_y() > home + tiny {
            broken.push(Broken::OnTheSystem(format!("{name} (the home edge)")));
        }
    }
    // 3
    let mut rows: Vec<Tile> = Vec::new();
    for t in l.tiles.iter().filter(|t| !t.buttons.is_empty()) {
        if rows.contains(&t.tile) {
            broken.push(Broken::Twice(format!("{:?}", t.tile)));
        }
        rows.push(t.tile);
    }
    // (A board may have a space bar under each thumb, or a modifier on each side, as a
    // laptop has: those are meant twice.)
    for (i, a) in l.keys.iter().enumerate().filter(|(_, k)| k.key != crate::keys::KeyId::Space && !k.key.is_modifier())
    {
        if l.keys[i + 1..].iter().any(|b| b.key == a.key) {
            broken.push(Broken::Twice(format!("key {}", a.key.legend())));
        }
    }
    // 4 (keys among themselves by their own cells; turned keys can touch at a corner)
    for (i, a) in l.keys.iter().enumerate() {
        for b in &l.keys[i + 1..] {
            if a.angle == 0.0 && b.angle == 0.0 && a.rect.inset(tiny, tiny).intersects(&b.rect) {
                broken.push(Broken::Overlap(format!("key {}", a.key.legend()), format!("key {}", b.key.legend())));
            }
        }
    }
    for (name, r) in &keys {
        for (other, o) in buttons.iter().chain(&pads) {
            if r.inset(tiny, tiny).intersects(o) {
                broken.push(Broken::Overlap(name.clone(), other.clone()));
            }
        }
    }
    for (i, (a, ra)) in buttons.iter().enumerate() {
        for (b, rb) in buttons[i + 1..].iter().chain(&pads) {
            if ra.inset(tiny, tiny).intersects(rb) {
                broken.push(Broken::Overlap(a.clone(), b.clone()));
            }
        }
    }
    // 5
    // (Measured against the board's own typical key, the middle one by size, since a board
    // can be made narrower or shorter as a whole.)
    let mut shorts: Vec<f64> = l.keys.iter().map(|k| k.rect.width.min(k.rect.height)).collect();
    shorts.sort_by(f64::total_cmp);
    let typical = shorts.get(shorts.len() / 2).copied().unwrap_or(0.0);
    for k in &l.keys {
        if k.rect.width.min(k.rect.height) < SMALLEST_KEY * typical - tiny {
            broken.push(Broken::TooSmall(format!("key {}", k.key.legend())));
        }
    }
    for (name, r) in &buttons {
        if r.width.min(r.height) < SMALLEST_BUTTON - tiny {
            broken.push(Broken::TooSmall(name.clone()));
        }
    }
    broken
}

/// Rule 6, for an arrangement left at full size: upright, the keys take at least
/// [`KEYS_SHARE`] of the glass's height. (Checked apart, since making the board smaller by
/// hand is allowed to break it.)
pub fn keys_share(l: &Layout, area: Rect) -> Option<Broken> {
    let share = l.board.height / area.height;
    (area.height > area.width && share < KEYS_SHARE).then_some(Broken::KeysSqueezed(share))
}

/// The box round `r` turned by `angle` about its middle.
fn turned(r: Rect, angle: f64) -> Rect {
    if angle == 0.0 {
        return r;
    }
    let (s, c) = (angle.sin().abs(), angle.cos().abs());
    let (w, h) = (r.width * c + r.height * s, r.width * s + r.height * c);
    Rect::new(r.mid_x() - w / 2.0, r.mid_y() - h / 2.0, w, h)
}
