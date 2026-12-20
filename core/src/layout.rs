//! The layout engine: (board, screen, reserved areas) -> a rectangle for every key.
//!
//! One pure function, [`layout`]. Same inputs, same output, always.
//!
//! How it decides, in order:
//!
//! 1. **Usable area.** Start from the whole screen; cut off each `edge` reserve (the top bar).
//! 2. **Trackpad share.** With the trackpad `above`, keep its `share` of the height for it; the
//!    board gets the rest.
//! 3. **Pitch** (the size of one key unit). As big as the width allows (both halves plus the gap
//!    between them), then capped by the height (all rows must fit) and by `unit.max_mm`. With a
//!    hinge running top to bottom, each half must fit on its own panel instead.
//! 4. **Place.** The board is centred vertically. Each half anchors to its screen edge, or to the
//!    hinge (or the middle) with a fixed gap. Keys get their slot's rectangle: tall keys (a 2u x
//!    2u Return) span rows, half-slot keys (stacked arrows) take half a slot.
//! 5. **Avoid.** If a key lands on a reserved rectangle (a `corner` reserve, or any rectangle
//!    the app passes in, like a camera cutout), lay out again in a smaller box: narrower, or
//!    shorter, whichever keeps bigger keys. Up to three times.
//! 6. **Trackpad.** The space left above the board, and the gap between the halves.
//!
//! Key rectangles are whole *cells*: neighbours touch, with no gap. That makes every point on
//! the board hit a key. The visible cap is drawn smaller ([`PlacedKey::cap`]).
//!
//! Ported from Duo Keys' `KeyLayout.swift`, with the hard-coded tables replaced by board files.

use crate::bubbles::{BubbleKind, PlacedBubble};
use crate::dsl::{Anchor, Board, Corner, Edge, Fit, Half, Part, ReserveArea, Side, TrackpadPlace};
use crate::geometry::{Point, Rect, Size};
use crate::keys::KeyId;
use crate::tiles::{Action, PlacedTile};

/// Space between each half and a physical hinge, points.
pub const HINGE_PAD: f64 = 6.0;
/// How far a dodge keeps keys from the reserved rectangle they hit, points.
pub const AVOID_PAD: f64 = 4.0;
/// How many times the board may shrink to dodge reserved areas.
pub const AVOID_TRIES: usize = 3;
/// The smallest trackpad worth keeping above the board, points.
pub const MIN_TRACKPAD: f64 = 8.0;

/// The screen to lay out on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Screen {
    /// The whole screen, points.
    pub size: Size,
    /// Its density, for the `unit.max_mm` cap.
    pub points_per_mm: f64,
    /// The hinge's dead zone, if the device has one (the open Duo).
    pub hinge: Option<Rect>,
}

/// One key on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedKey {
    pub key: KeyId,
    pub side: Side,
    /// The key's whole cell (touches its neighbours), before turning.
    pub rect: Rect,
    /// Turned this far about the cell's centre, radians, clockwise on screen. 0 on a flat
    /// board; the thumb-arc shape (`arrange.rs`) turns keys to face the thumb.
    pub angle: f64,
}

impl PlacedKey {
    /// Whether `p` is on this key, `grow` points round it included. Hit-test with this.
    pub fn contains(&self, p: Point, grow: f64) -> bool {
        let c = Point::new(self.rect.mid_x(), self.rect.mid_y());
        // Turn the point back by the key's angle, then test the plain rectangle.
        let (sin, cos) = (-self.angle).sin_cos();
        let (dx, dy) = (p.x - c.x, p.y - c.y);
        let local = Point::new(c.x + dx * cos - dy * sin, c.y + dx * sin + dy * cos);
        self.rect.inset(-grow, -grow).contains(local)
    }

    /// The cap to draw: the cell with `gap` points of space shared with each neighbour.
    pub fn cap(&self, gap: f64) -> Rect {
        self.rect.inset(gap / 2.0, gap / 2.0)
    }
}

/// What a touch landed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Key(KeyId),
    /// Off the keys (the margins); `nearest` is a key within reach, for a tap that just missed.
    Gap {
        nearest: Option<KeyId>,
    },
    Hinge,
    Trackpad,
    /// The pointing stick round the camera: hold and lean to move the pointer.
    Stick,
    /// A button on a tile in the free glass (Touch Bar, gestures: see [`crate::tiles`]).
    Tile(Action),
    /// A bubble floating over the glass ([`crate::bubbles`]).
    Bubble(BubbleKind),
    /// The app's click buttons (drawn by the app, not laid out here yet).
    LeftClick,
    RightClick,
    /// The app's own controls (the top bar): touches there are ignored by the reducer.
    Chrome,
}

/// The finished layout.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub keys: Vec<PlacedKey>,
    /// One key unit, points.
    pub pitch: f64,
    /// One row, points (the pitch unless rows are taller).
    pub row_height: f64,
    /// The box around every key.
    pub board: Rect,
    /// Trackpad areas (above the board, between the halves).
    pub trackpad: Vec<Rect>,
    pub hinge: Option<Rect>,
    /// Every rectangle keys were kept off (runtime reserves and `corner` reserves).
    pub avoided: Vec<Rect>,
    /// True when no key overlaps an avoided rectangle.
    pub clear: bool,
    /// True when keys came out smaller than `unit.min_mm`.
    pub cramped: bool,
    /// The pointing stick, on boards that have one and a screen with a camera to ring.
    pub stick: Option<Stick>,
    /// The app's menu button, a circle round the camera (its square here), on boards that
    /// want one: the camera's corner is dead glass for keys anyway, so it holds the menu.
    pub menu: Option<Rect>,
    /// The island: on boards with the menu round the camera, a capsule wrapping the camera
    /// and reaching out across the glass, like the Dynamic Island. It shows the connection
    /// at a glance, and opens into the controls. It stays by the camera. Set by
    /// [`crate::arrange::arrange`]; `None` until then.
    pub island: Option<Rect>,
    /// What fills the free glass (once arranged; see [`crate::tiles`]). The trackpad tiles'
    /// rectangles are also in `trackpad`.
    pub tiles: Vec<PlacedTile>,
    /// The bubbles floating over the glass (once arranged; see [`crate::bubbles`]).
    pub bubbles: Vec<PlacedBubble>,
    /// Glass the app's own controls must keep clear of too: the island and the status iOS
    /// draws by the closed Duo's camera (once arranged).
    pub keep_clear: Option<Rect>,
    /// Hexagon keys in a honeycomb (the Hex mode, [`crate::arrange::Mode::Hex`]): each key's
    /// rectangle is the part of its hexagon that's its alone, and the app draws the hexagon
    /// round it: its top and bottom points reach a sixth of the rectangle's height into the rows
    /// above and below, where the neighbours' hexagons leave room for them.
    pub hex: bool,
}

/// A pointing stick on glass, ringed round the camera cutout, like the red nub between a
/// laptop's G, H and B. Glass can't feel a push, so a lean stands in for one: put a finger on
/// the ring and roll it, and the pointer keeps moving towards where it rolled, faster the
/// further it went (see [`crate::input`]). The keys keep clear of the ring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stick {
    pub centre: Point,
    /// The red ring, points from the centre.
    pub ring: f64,
    /// How far out a touch still counts as on the stick (a little past the ring).
    pub reach: f64,
    /// Keys keep out of this square round it.
    pub clear: Rect,
}

/// The ring, this far outside the cutout, mm: a fingertip's width of red to aim at.
const STICK_RING_MM: f64 = 2.0;
/// Touches this far outside the ring still land on the stick (unless they're on a key), mm.
const STICK_REACH_MM: f64 = 2.0;
/// The menu button's ring round the camera, and the glass kept clear round it, mm.
const MENU_RING_MM: f64 = 2.5;
const MENU_CLEAR_MM: f64 = 2.0;

/// Keys keep this far outside the ring, mm.
const STICK_CLEAR_MM: f64 = 0.5;

impl Stick {
    /// A stick at `centre`, its ring `ring` points out, touches counting to `reach`; keys
    /// keep a little outside the ring.
    pub fn new(centre: Point, ring: f64, reach: f64) -> Stick {
        let r = ring + (reach - ring) / 4.0;
        Stick { centre, ring, reach, clear: Rect::new(centre.x - r, centre.y - r, 2.0 * r, 2.0 * r) }
    }
}

/// The stick round `camera`, the cutout, on a screen with `ppm` points per mm.
fn stick_round(camera: Rect, ppm: f64) -> Stick {
    let ring = camera.width.max(camera.height) / 2.0 + STICK_RING_MM * ppm;
    let centre = Point::new(camera.mid_x(), camera.mid_y());
    let r = ring + STICK_CLEAR_MM * ppm;
    Stick {
        centre,
        ring,
        reach: ring + STICK_REACH_MM * ppm,
        clear: Rect::new(centre.x - r, centre.y - r, 2.0 * r, 2.0 * r),
    }
}

impl Layout {
    /// What is under `p`.
    pub fn zone_at(&self, p: Point) -> Zone {
        // Bubbles float over everything.
        if let Some(b) = self.bubbles.iter().find(|b| b.contains(p)) {
            return Zone::Bubble(b.kind);
        }
        // Inside the ring the stick wins, even over a key it was dragged onto.
        if self.stick.is_some_and(|s| p.distance(s.centre) <= s.ring) {
            return Zone::Stick;
        }
        if let Some(k) = self.keys.iter().find(|k| k.contains(p, 0.0)) {
            return Zone::Key(k.key);
        }
        if let Some(b) = self.tiles.iter().flat_map(|t| &t.buttons).find(|b| b.rect.contains(p)) {
            return Zone::Tile(b.action);
        }
        if self.stick.is_some_and(|s| p.distance(s.centre) <= s.reach) {
            return Zone::Stick;
        }
        if self.hinge.is_some_and(|h| h.inset(-HINGE_PAD, 0.0).contains(p)) {
            return Zone::Hinge;
        }
        if self.trackpad.iter().any(|t| t.contains(p)) {
            return Zone::Trackpad;
        }
        // Within reach of a key: that key, for a tap that just missed.
        let reach = self.pitch * 0.15;
        let nearest = self.keys.iter().find(|k| k.contains(p, reach)).map(|k| k.key);
        Zone::Gap { nearest }
    }
}

/// The glass along the screen's bottom edge kept clear of keys, points. A touch that starts
/// there is iOS's own swipe (home, the app switcher): a thumb sliding up from a space bar
/// sitting on that edge, to move the pointer, would close the app instead.
pub const HOME_EDGE: f64 = 20.0;

/// `area` stopping [`HOME_EDGE`] short of the bottom of `screen` (it may already), and never
/// less than half itself.
pub fn clear_of_home_edge(area: Rect, screen: Rect) -> Rect {
    let bottom = area.max_y().min(screen.max_y() - HOME_EDGE).max(area.y + area.height * 0.5);
    Rect::new(area.x, area.y, area.width, bottom - area.y)
}

/// Lays `board` out on `screen`, keeping keys off every rectangle in `reserved` (in screen
/// points, like a camera cutout the OS reports).
pub fn layout(board: &Board, screen: &Screen, reserved: &[Rect]) -> Layout {
    let whole = Rect::from_size(screen.size);

    // 1. Usable area: the screen minus edge strips, and the home edge along the bottom.
    let area = board.reserves.iter().fold(whole, |a, r| match r.area {
        ReserveArea::Edge { edge, size } => cut(a, edge, size),
        ReserveArea::Corner { .. } => a,
    });
    let area = clear_of_home_edge(area, whole);

    // The stick rings the camera the screen reports, or else the board's guess at it.
    let guessed_camera =
        board.reserves.iter().find(|r| r.name == "camera").and_then(|r| corner_rect(r.area, screen.size));
    let stick = board
        .stick
        .then(|| reserved.first().copied().or(guessed_camera))
        .flatten()
        .map(|camera| stick_round(camera, screen.points_per_mm));

    // Or a menu button round it: the cutout plus a ring, with glass kept clear round that.
    let camera = reserved.first().copied().or(guessed_camera);
    let menu = camera.filter(|_| board.camera_button).map(|c| {
        let r = c.width.max(c.height) / 2.0 + MENU_RING_MM * screen.points_per_mm;
        Rect::new(c.mid_x() - r, c.mid_y() - r, 2.0 * r, 2.0 * r)
    });
    let menu_clear =
        menu.map(|m| m.inset(-MENU_CLEAR_MM * screen.points_per_mm, -MENU_CLEAR_MM * screen.points_per_mm));

    // Everything keys must stay off: the app's rectangles, the board's corner boxes, the
    // stick's reach, and the glass round the menu button.
    let avoided: Vec<Rect> = reserved
        .iter()
        .copied()
        .chain(board.reserves.iter().filter_map(|r| corner_rect(r.area, screen.size)))
        .chain(stick.map(|s| s.clear))
        .chain(menu_clear)
        .collect();

    // 2. The trackpad's share comes off the top.
    let above = board.trackpad.place.contains(&TrackpadPlace::Above);
    let board_box = if above { cut(area, Edge::Top, area.height * board.trackpad.share) } else { area };

    // 3-5. Place, then dodge whatever the keys land on.
    let first = (place(board, board_box, screen), board_box);
    let (placed, _) = (0..AVOID_TRIES).fold(first, |(current, bx), _| match first_hit(&current.keys, &avoided) {
        None => (current, bx),
        Some(hit) => dodge(board, screen, bx, hit),
    });

    // 6. Trackpad areas.
    let bounds = bounding_box(placed.keys.iter().map(|k| k.rect)).unwrap_or_default();
    let over = above
        .then(|| Rect::new(area.x, area.y, area.width, bounds.y - AVOID_PAD - area.y))
        .filter(|t| t.height >= MIN_TRACKPAD);
    let between = board
        .trackpad
        .place
        .contains(&TrackpadPlace::Between)
        .then(|| between_halves(&placed.keys, placed.pitch))
        .flatten();

    Layout {
        clear: first_hit(&placed.keys, &avoided).is_none(),
        cramped: placed.pitch < board.unit.min_mm * screen.points_per_mm,
        board: bounds,
        trackpad: over.into_iter().chain(between).collect(),
        hinge: screen.hinge,
        avoided,
        keys: placed.keys,
        pitch: placed.pitch,
        row_height: placed.row_height,
        stick,
        menu,
        island: None,
        tiles: Vec::new(),
        bubbles: Vec::new(),
        keep_clear: None,
        hex: false,
    }
}

/// Keys placed in one box (before the trackpad is worked out).
#[derive(Debug, Clone, PartialEq)]
struct Placement {
    keys: Vec<PlacedKey>,
    pitch: f64,
    row_height: f64,
}

/// Steps 3 and 4: the pitch, then every key's rectangle, inside `bx`.
fn place(board: &Board, bx: Rect, screen: &Screen) -> Placement {
    let inner = bx.inset(board.margin, board.margin);
    let rows = board.rows() as f64;
    let columns = |side| board.half(side).map_or(0.0, |h| h.columns);
    let (left_cols, right_cols) = (columns(Side::Left), columns(Side::Right));

    // A hinge running top to bottom splits the board across two panels, when the board has two
    // halves and they hug the hinge.
    let panel_hinge = screen.hinge.filter(|h| {
        h.height > h.width && board.halves.len() == 2 && board.halves.iter().all(|h| h.anchor == Anchor::Hinge)
    });

    // How big a unit may be, by width.
    let by_width = match panel_hinge {
        Some(h) => ((h.x - HINGE_PAD - inner.x) / left_cols).min((inner.max_x() - h.max_x() - HINGE_PAD) / right_cols),
        None => inner.width / units_across(board),
    };
    let by_height = inner.height / (rows * board.unit.row);
    let max_pitch = board.unit.max_mm * screen.points_per_mm;
    let pitch = by_width.min(by_height).min(max_pitch).max(0.0);

    // Rows are `unit.row` pitches tall; `stretch` lets them grow into spare height.
    let square = pitch * board.unit.row;
    let row_height = match board.fit {
        Fit::Width => square,
        Fit::Stretch => (inner.height / rows).min(pitch * board.unit.row_max).max(square),
    };

    // Centred vertically.
    let y0 = inner.y + (inner.height - rows * row_height) / 2.0;

    // Where the gap between the halves is centred: the hinge, or wherever centres the whole
    // board in the box (the halves can differ in width).
    let gap_centre = match panel_hinge {
        Some(h) => h.mid_x(),
        None => inner.mid_x() - (right_cols - left_cols) * pitch / 2.0,
    };

    let keys = board
        .halves
        .iter()
        .flat_map(|half| {
            let x0 = half_x0(board, half, inner, pitch, gap_centre, panel_hinge);
            half.slots.iter().map(move |s| PlacedKey {
                key: s.key,
                side: half.side,
                rect: part_of(
                    Rect::new(
                        x0 + s.col * pitch,
                        y0 + s.row as f64 * row_height,
                        s.width * pitch,
                        s.height as f64 * row_height,
                    ),
                    s.part,
                ),
                angle: 0.0,
            })
        })
        .collect();

    Placement { keys, pitch, row_height }
}

/// Units across the whole board: both halves and the gap, or the one half.
fn units_across(board: &Board) -> f64 {
    match board.halves.as_slice() {
        [one] => one.columns,
        halves => halves.iter().map(|h| h.columns).sum::<f64>() + board.gap,
    }
}

/// The left edge of a half.
fn half_x0(board: &Board, half: &Half, inner: Rect, pitch: f64, gap_centre: f64, panel_hinge: Option<Rect>) -> f64 {
    let width = half.columns * pitch;
    let alone = board.halves.len() == 1;
    match (half.anchor, half.side) {
        (Anchor::Edge, Side::Left) => inner.x,
        (Anchor::Edge, Side::Right) => inner.max_x() - width,
        (Anchor::Hinge, _) if alone => inner.mid_x() - width / 2.0,
        (Anchor::Hinge, Side::Left) => {
            panel_hinge.map_or(gap_centre - board.gap * pitch / 2.0, |h| h.x - HINGE_PAD) - width
        }
        (Anchor::Hinge, Side::Right) => {
            panel_hinge.map_or(gap_centre + board.gap * pitch / 2.0, |h| h.max_x() + HINGE_PAD)
        }
    }
}

/// The part of a slot a key takes.
fn part_of(r: Rect, part: Part) -> Rect {
    let (hw, hh) = (r.width / 2.0, r.height / 2.0);
    match part {
        Part::Whole => r,
        Part::Top => Rect::new(r.x, r.y, r.width, hh),
        Part::Bottom => Rect::new(r.x, r.y + hh, r.width, hh),
        Part::Left => Rect::new(r.x, r.y, hw, r.height),
        Part::Right => Rect::new(r.x + hw, r.y, hw, r.height),
    }
}

/// `r` with a strip of `size` points cut off one edge.
fn cut(r: Rect, edge: Edge, size: f64) -> Rect {
    match edge {
        Edge::Top => Rect::new(r.x, r.y + size, r.width, r.height - size),
        Edge::Bottom => Rect::new(r.x, r.y, r.width, r.height - size),
        Edge::Left => Rect::new(r.x + size, r.y, r.width - size, r.height),
        Edge::Right => Rect::new(r.x, r.y, r.width - size, r.height),
    }
}

/// A corner reserve's rectangle on this screen.
fn corner_rect(area: ReserveArea, s: Size) -> Option<Rect> {
    match area {
        ReserveArea::Edge { .. } => None,
        ReserveArea::Corner { corner, width: w, height: h } => Some(match corner {
            Corner::TopLeft => Rect::new(0.0, 0.0, w, h),
            Corner::TopRight => Rect::new(s.width - w, 0.0, w, h),
            Corner::BottomLeft => Rect::new(0.0, s.height - h, w, h),
            Corner::BottomRight => Rect::new(s.width - w, s.height - h, w, h),
        }),
    }
}

/// The first avoided rectangle any key overlaps.
fn first_hit(keys: &[PlacedKey], avoid: &[Rect]) -> Option<Rect> {
    avoid.iter().copied().find(|r| keys.iter().any(|k| k.rect.intersects(r)))
}

/// Step 5: lay out again in a box that leaves `hit` alone. Two tries, narrower (the side away
/// from `hit`) and shorter (above or below it); keep whichever is clear with bigger keys.
fn dodge(board: &Board, screen: &Screen, bx: Rect, hit: Rect) -> (Placement, Rect) {
    let narrower = if hit.mid_x() < bx.mid_x() {
        Rect::new(hit.max_x() + AVOID_PAD, bx.y, bx.max_x() - (hit.max_x() + AVOID_PAD), bx.height)
    } else {
        Rect::new(bx.x, bx.y, hit.x - AVOID_PAD - bx.x, bx.height)
    };
    let shorter = if hit.mid_y() > bx.mid_y() {
        Rect::new(bx.x, bx.y, bx.width, hit.y - AVOID_PAD - bx.y)
    } else {
        Rect::new(bx.x, hit.max_y() + AVOID_PAD, bx.width, bx.max_y() - (hit.max_y() + AVOID_PAD))
    };
    let attempt = |b: Rect| {
        let p = place(board, b, screen);
        let clear = p.pitch > 0.0 && !p.keys.iter().any(|k| k.rect.intersects(&hit));
        (p, b, clear)
    };
    let (a, b) = (attempt(narrower), attempt(shorter));
    let pick = match (a.2, b.2) {
        (true, false) => a,
        (false, true) => b,
        // Both clear, or neither: bigger keys win.
        _ if a.0.pitch >= b.0.pitch => a,
        _ => b,
    };
    (pick.0, pick.1)
}

/// The smallest rectangle around all of them (`None` for none).
fn bounding_box(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    rects.reduce(|a, b| a.union(&b))
}

/// The gap between the halves, as a trackpad strip, when it's at least half a key wide.
fn between_halves(keys: &[PlacedKey], pitch: f64) -> Option<Rect> {
    let side = |s| bounding_box(keys.iter().filter(|k| k.side == s).map(|k| k.rect));
    let (l, r) = (side(Side::Left)?, side(Side::Right)?);
    let width = r.x - l.max_x();
    let (top, bottom) = (l.y.min(r.y), l.max_y().max(r.max_y()));
    (width >= pitch * 0.5).then(|| Rect::new(l.max_x() + pitch * 0.1, top, width - pitch * 0.2, bottom - top))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::Library;

    fn screen(w: f64, h: f64) -> Screen {
        Screen { size: Size::new(w, h), points_per_mm: 6.0, hinge: None }
    }

    #[test]
    fn pitch_never_passes_max_mm() {
        let lib = Library::builtin();
        let l = layout(lib.board("split").unwrap(), &Screen { points_per_mm: 10.0, ..screen(1376.0, 1032.0) }, &[]);
        assert!(l.pitch <= 190.0 + 1e-9);
    }

    #[test]
    fn the_open_duo_splits_across_the_hinge() {
        // Ported: a Duo laid flat, hinge top to bottom.
        let hinge = Rect::new(418.0, 0.0, 24.0, 420.0);
        let s = Screen { hinge: Some(hinge), ..screen(860.0, 420.0) };
        let l = layout(Library::builtin().board("split").unwrap(), &s, &[]);
        assert!(l.keys.iter().filter(|k| k.side == Side::Left).all(|k| k.rect.max_x() <= hinge.x));
        assert!(l.keys.iter().filter(|k| k.side == Side::Right).all(|k| k.rect.x >= hinge.max_x()));
        assert_eq!(l.zone_at(Point::new(430.0, 300.0)), Zone::Hinge);
        assert!(l.pitch > 40.0 && l.pitch / 6.0 <= 19.0 + 1e-9);
    }

    #[test]
    fn a_reserved_rect_is_dodged() {
        // Something on the left edge where the left half would go: the board moves off it.
        let lib = Library::builtin();
        let notch = Rect::new(0.0, 150.0, 40.0, 120.0);
        let l = layout(lib.board("iphone-landscape").unwrap(), &screen(912.0, 420.0), &[notch]);
        assert!(l.clear);
        assert!(l.keys.iter().all(|k| !k.rect.intersects(&notch)));
    }

    #[test]
    fn zones_find_keys_and_the_trackpad() {
        let l = layout(Library::builtin().board("split").unwrap(), &screen(874.0, 402.0), &[]);
        let q = l.keys.iter().find(|k| k.key == KeyId::Q).unwrap();
        assert_eq!(l.zone_at(Point::new(q.rect.mid_x(), q.rect.mid_y())), Zone::Key(KeyId::Q));
        let strip = l.trackpad.last().unwrap();
        assert_eq!(l.zone_at(Point::new(strip.mid_x(), strip.mid_y())), Zone::Trackpad);
        assert!(l.keys.iter().all(|k| !k.rect.intersects(strip)));
    }
}
