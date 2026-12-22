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

use crate::bubbles::{self, Bubble, MAX_BUBBLES};
use crate::dsl::Side;
use crate::geometry::{Point, Rect};
use crate::keys::KeyId;
use crate::layout::{Layout, MIN_TRACKPAD, PlacedKey, Stick, clear_of_home_edge};
use crate::rules::EDGE;
use crate::tiles::{self, Spot, Tile, Tiles};

/// Glass left beside the keys when they're made as wide as they go, points.
const WIDEN_MARGIN: f64 = 8.0;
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
    /// Keys narrower (down to [`MIN_SCALE`]) or wider (as far as the glass goes), on top of `scale`: `None` is 1. On the
    /// open Duo, where the halves can't move apart across the hinge, this is what G+H changes.
    pub width: Option<f64>,
    /// The thumb-arc shape: each half fanned round its thumb ([`fan`]). `None` is flat.
    pub fan: Option<bool>,
    /// With the thumb arc, one space bar joining the halves along the bottom instead of one
    /// under each thumb (not across a hinge). `None` is one each.
    pub join_space: Option<bool>,
    /// Keys shorter (down to [`MIN_SCALE`]) or taller (as far as the glass goes), on top of
    /// `scale`: `None` is 1. What 1+0 changes.
    pub height: Option<f64>,
    /// The board's mode, picked in Arrange ([`Mode`]); `None` is as arranged by hand.
    pub mode: Option<Mode>,
    /// What each spot of free glass holds (`tiles.rs`): unset spots get a trackpad (if
    /// `trackpad` is on) or nothing.
    pub tiles: Tiles,
    /// The pointing stick shown or hidden: `None` as the board has it (round the camera on
    /// the closed Duo, none elsewhere).
    pub stick: Option<bool>,
    /// Where the stick was dragged to, as shares of the usable area (0 to 1 across and down),
    /// so it lands in the same place when the screen turns; `None` round the camera, or in
    /// the middle of the free glass.
    pub stick_at: Option<Point>,
    /// Which thumb One hand fans round, upright: `None` is the camera's side (the hand that
    /// holds the phone there), or the right if there's no camera to go by.
    pub hand: Option<Side>,
    /// The bubbles floating over the glass ([`crate::bubbles`]), where they were put.
    pub bubbles: [Option<Bubble>; MAX_BUBBLES],
    /// How far the thumb arc bends rows round the thumb, 0 (flat) to 1 (the whole quarter
    /// circle): the curve slider. `None` is [`FAN_BEND`].
    pub curve: Option<f64>,
    /// How far across the glass the one-handed sweep reaches, 0.5 to 1 (shorter is easier
    /// to reach with the thumb, with smaller keys). `None` is [`ONE_HAND_ACROSS`].
    pub reach: Option<f64>,
}

impl Default for Arrangement {
    fn default() -> Self {
        Arrangement {
            scale: 1.0,
            dx: 0.0,
            dy: 0.0,
            gap: None,
            trackpad: None,
            width: None,
            fan: None,
            join_space: None,
            tiles: Tiles::default(),
            mode: None,
            height: None,
            stick: None,
            stick_at: None,
            hand: None,
            bubbles: [None; MAX_BUBBLES],
            curve: None,
            reach: None,
        }
    }
}

/// Applies `a` to a layout. `area` is the usable screen (below the top bar); `board_has_trackpad`
/// is the board file's own choice, used when `a.trackpad` is `None`.
pub fn arrange(l: &Layout, area: Rect, board_has_trackpad: bool, a: &Arrangement) -> Layout {
    // No room yet (a window mid-fold or mid-turn can briefly be nothing): leave the board as
    // the file has it, with no tiles, until the real size arrives.
    let sane = |v: f64| v.is_finite() && v >= 1.0;
    if !sane(area.width) || !sane(area.height) || !sane(l.pitch) || !sane(l.board.width) || !sane(l.board.height) {
        return Layout { tiles: Vec::new(), trackpad: Vec::new(), stick: None, bubbles: Vec::new(), ..l.clone() };
    }
    let a = &with_mode(l, area, a);
    let scale = a.scale.clamp(MIN_SCALE, 1.0);
    // How far an arc bends (the curve slider).
    let bend = a.curve.unwrap_or(FAN_BEND).clamp(0.0, 1.0);
    let pitch = l.pitch * scale;
    // Held upright with no hinge, an arc is always the one-handed sweep round the holding
    // thumb, never two split halves (too narrow upright to hold with both thumbs): in One
    // hand, with the thumb arc on, and by default on the closed Duo (its camera ring, `menu`,
    // marks it) until a mode or the arc is chosen.
    let sweep = a.mode == Some(Mode::OneHand)
        || a.fan == Some(true)
        || (a.mode.is_none() && a.fan.is_none() && l.menu.is_some());
    let arc_hand = (sweep && upright(l, area)).then(|| holding_hand(l, a, area));
    // Hex: a honeycomb of hexagon keys (`honeycomb`), never fanned.
    let hex = a.mode == Some(Mode::Hex);

    // The island: round the camera, and the keys keep off it.
    let island = l.menu.map(|ring| island(ring, area));

    // Steps 1 to 3 place the keys on `area`; done again on the glass beside the menu ring
    // (the closed Duo's camera) if they'd land on it, as Full screen and the arc can.
    let place_keys = |area: Rect| -> Vec<PlacedKey> {
        // 1. Split or join (not across a hinge: the halves stay on their panels; except in
        //    one hand, where the whole board sits on the right-hand panel).
        let panel_hinge = l.hinge.is_some_and(|h| h.height > h.width) && a.mode != Some(Mode::OneHand);
        let keys = match a.gap {
            // Hex: the board, joined, re-laid as a honeycomb (sized and moved like any other).
            _ if hex => honeycomb(&regap(&l.keys, 0.0), l.pitch),
            // (The one-handed sweep is always one block: no gap.)
            Some(gap) if !panel_hinge && arc_hand.is_none() => regap(&l.keys, gap.max(0.0) * l.pitch),
            _ => l.keys.clone(),
        };

        // 2. Size, about the board's centre; across a hinge, each half about its hinge edge, so
        //    it stays hugging the hinge rather than sliding onto it.
        let all = bounds(&keys).unwrap_or_default();
        let side = |s| bounds_of(keys.iter().filter(|k| k.side == s));
        // Wider only as far as the glass goes: each half to its own panel's outer edge across a
        // hinge, or the whole board to the screen's edges.
        let room = |space: f64, keys: f64| if keys > 0.0 { (space - WIDEN_MARGIN) / keys } else { 1.0 };
        let widest = match (panel_hinge, l.hinge, side(Side::Left), side(Side::Right)) {
            (true, Some(h), Some(lh), Some(rh)) => {
                room(h.x - area.x, lh.width).min(room(area.max_x() - h.max_x(), rh.width))
            }
            _ => room(area.width, all.width),
        };
        // (The thumb arc places keys itself, out to the panel's edges: let it stretch that far.)
        let fanned = a.fan == Some(true);
        let widest = if fanned { widest.max(1.0 / FAN_ACROSS) } else { widest };
        let width = a.width.unwrap_or(1.0).clamp(MIN_SCALE, (widest / scale).max(MIN_SCALE));
        // Taller only as far as the glass goes, top to bottom.
        let tallest = room(area.height, all.height);
        let tallest = if fanned { tallest.max(1.0 / FAN_UP) } else { tallest };
        let height = a.height.unwrap_or(1.0).clamp(MIN_SCALE, (tallest / scale).max(MIN_SCALE));
        let pivot = |s: Side| match (panel_hinge, s, side(s)) {
            (true, Side::Left, Some(half)) => Point::new(half.max_x(), all.mid_y()),
            (true, Side::Right, Some(half)) => Point::new(half.x, all.mid_y()),
            _ => Point::new(all.mid_x(), all.mid_y()),
        };
        let keys: Vec<PlacedKey> = keys
            .iter()
            .map(|k| PlacedKey { rect: scaled(k.rect, pivot(k.side), scale * width, scale * height), ..*k })
            .collect();

        // 3. Move, then keep every key on the usable area. (Or fan each half round its thumb,
        //    which places the keys itself.)
        let moved = shift(&keys, a.dx, a.dy);
        match bounds(&moved) {
            _ if arc_hand.is_some() => {
                let sweep = Sweep {
                    bend,
                    reach: a.reach.unwrap_or(ONE_HAND_ACROSS).clamp(0.5, 1.0),
                    // Taller or shorter (1+0, the edge handles), within keys that stay about
                    // square: never the tall slivers a stretched flat board would bend into.
                    rise: ONE_HAND_RISE * a.height.unwrap_or(1.0).clamp(0.75, 1.25),
                    shape: bounds(&l.keys).map_or(0.33, |b| b.height / b.width.max(1.0)),
                };
                // Then moved where it was dragged, and kept on the glass.
                let swept = joined_space(one_thumb_arc(&keys, area, arc_hand.unwrap_or(Side::Right), sweep));
                let swept = shift(&swept, a.dx, a.dy);
                // (Kept on by the keys' turned footprints, so no corner pokes off.)
                match swept.iter().map(footprint).reduce(|a, b| a.union(&b)) {
                    Some(b) => shift(
                        &swept,
                        back_inside(b.x, b.width, area.x, area.width),
                        back_inside(b.y, b.height, area.y, area.height),
                    ),
                    None => swept,
                }
            }
            _ if a.fan == Some(true) => {
                let fanned = fan(&keys, area, l.hinge.filter(|_| panel_hinge), scale * width, scale * height, bend);
                match (a.join_space == Some(true), l.hinge.filter(|_| panel_hinge)) {
                    (true, None) => joined_space(fanned),
                    // Across a hinge: no key can sit on it, so each space bar runs up to it.
                    (true, Some(h)) => space_to_hinge(fanned, h, l.pitch * 0.1),
                    _ => fanned,
                }
            }
            Some(b) => shift(
                &moved,
                back_inside(b.x, b.width, area.x, area.width),
                back_inside(b.y, b.height, area.y, area.height),
            ),
            None => moved,
        }
    };
    let keep_off = island.or(l.menu).map(|m| m.inset(-pitch * 0.2, -pitch * 0.2));
    // Tiles also keep off the status iOS draws by the closed Duo's camera (clock, battery,
    // Wi-Fi), on the side towards the middle: under a camera at the top, above one low down.
    let wide = area.width > area.height;
    let status = l.menu.filter(|ring| wide || ring.y < area.y + ring.height).map(|ring| status_by(ring, area));
    let tiles_keep_off = match (keep_off, status) {
        (Some(k), Some(s)) => Some(k.union(&s.inset(-pitch * 0.2, -pitch * 0.2))),
        (k, s) => k.or(s),
    };
    // Sideways on the closed Duo, the camera's whole column is kept for the controls and a
    // trackpad running along it (a Right or Left spot), and the keys get the rest.
    let column = l.menu.filter(|_| wide).map(|ring| camera_column(ring, area, pitch));
    // Keys stay a little above the bottom edge: a touch that starts on that edge is iOS's
    // (home and the app switcher), so a thumb sliding up from the space bar to move the
    // pointer would close the app instead.
    // And a little in from every edge of the glass (`rules::EDGE`).
    let key_area = clear_of_home_edge(area, area).inset(EDGE, EDGE);
    let mut keys = place_keys(column.map_or(key_area, |c| beside(key_area, c)));
    // Keys that land on the camera's island or the status by it (moved up there, say) go
    // into the glass beside them instead, never under the clock and battery.
    if let Some(k) = tiles_keep_off
        && keys.iter().any(|key| footprint(key).intersects(&k))
    {
        keys = place_keys(beside(key_area, k));
    }

    // 4. The free glass: each spot gets its tile (a trackpad by default, if they're on). A spot
    //    that runs into the menu button (the closed Duo's camera ring) stops short of it.
    let board = bounds(&keys).unwrap_or_default();
    let default = if a.trackpad.unwrap_or(board_has_trackpad) { Tile::Trackpad } else { Tile::Empty };
    // (Glass between the halves narrower than a key is no use for anything: left out.)
    let spots: Vec<_> = tiles::spots(&keys, area.inset(EDGE, EDGE), pitch * TRACKPAD_MARGIN, MIN_TRACKPAD)
        .into_iter()
        // Nothing over the hinge: a spot across it keeps its bigger side.
        .map(|(spot, r)| {
            (spot, l.hinge.filter(|h| h.height > h.width && h.intersects(&r)).map_or(r, |h| off_hinge(r, h)))
        })
        .filter(|(spot, r)| *spot != Spot::Between || r.width >= pitch)
        .collect();
    let mut tiles = tiles::place(&spots, &a.tiles, default, pitch, tiles_keep_off);
    // Hex: each tile's buttons (media, function keys, gestures) as a honeycomb cluster too.
    if hex {
        for t in &mut tiles {
            t.buttons = tiles::cluster(&t.buttons, t.rect);
        }
    }
    let trackpad: Vec<Rect> = tiles.iter().filter(|t| t.tile == Tile::Trackpad).map(|t| t.rect).collect();

    // 5. The stick: where it was dragged, else round the camera, else in the free glass.
    let stick = a.stick.unwrap_or(l.stick.is_some()).then(|| {
        if let (None, Some(round_camera)) = (a.stick_at, l.stick) {
            return round_camera;
        }
        let ring = l.stick.map_or(pitch * 0.45, |s| s.ring);
        let free = trackpad.first().map(|t| Point::new(t.mid_x(), t.mid_y()));
        let dragged = a.stick_at.map(|f| Point::new(area.x + f.x * area.width, area.y + f.y * area.height));
        let centre = dragged
            .or(l.stick.map(|s| s.centre))
            .or(free)
            .unwrap_or(Point::new(area.mid_x(), area.max_y() - ring * 1.5));
        // The whole ring on the glass, never under the top bar.
        let inside = |v: f64, lo: f64, hi: f64| {
            if hi - lo < 2.0 * ring { (lo + hi) / 2.0 } else { v.max(lo + ring).min(hi - ring) }
        };
        let centre = Point::new(inside(centre.x, area.x, area.max_x()), inside(centre.y, area.y, area.max_y()));
        Stick::new(centre, ring, ring + pitch * 0.3)
    });

    // 6. The bubbles, where they were put.
    let bubbles = bubbles::place(&a.bubbles, area, pitch);

    Layout {
        stick,
        tiles,
        bubbles,
        keep_clear: tiles_keep_off,
        hex,
        island,
        clear: !keys.iter().any(|k| l.avoided.iter().any(|r| k.rect.intersects(r))),
        pitch,
        row_height: l.row_height * scale,
        board,
        trackpad,
        keys,
        ..l.clone()
    }
}

/// How far the closed Duo's status reaches from the camera's ring, in ring heights (the ring
/// included).
const STATUS_BY_CAMERA: f64 = 3.0;

/// The status beside the camera's `ring`: as wide as the ring, running from it towards the
/// middle of the glass, up or down.
fn status_by(ring: Rect, area: Rect) -> Rect {
    let h = ring.height * STATUS_BY_CAMERA;
    let y = if ring.mid_y() > area.mid_y() { ring.max_y() - h } else { ring.y };
    Rect::new(ring.x, y, ring.width, h)
}

/// Sideways, the column of glass the camera's ring sits in, edge to edge top to bottom:
/// the ring's width and a little, and never narrower than a key and a bit (room for a
/// trackpad along it).
fn camera_column(ring: Rect, area: Rect, pitch: f64) -> Rect {
    let w = (ring.width + pitch * 0.4).max(pitch * 1.2).min(area.width / 3.0);
    let x = if ring.mid_x() > area.mid_x() { area.max_x() - w } else { area.x };
    Rect::new(x, area.y, w, area.height)
}

/// The island's length, in its own heights: the camera's ring plus room for the connection.
const ISLAND_LONG: f64 = 2.6;

/// The island round the camera's `ring`: as tall as the ring, reaching from it towards the
/// middle of the glass (like the Dynamic Island round the iPhone's camera). It keeps the
/// ring's height and place even where the ring runs off the glass; only its length is kept on.
fn island(ring: Rect, area: Rect) -> Rect {
    // Sideways the camera's column is narrow: the island is the ring itself, condensed.
    if area.width > area.height {
        return ring;
    }
    let (w, h) = ((ring.height * ISLAND_LONG).min(area.width), ring.height.min(area.height));
    // (max then min, not clamp: clamp stops the app on a NaN.)
    let x = if ring.mid_x() > area.mid_x() { ring.max_x() - w } else { ring.x };
    Rect::new(x.min(area.max_x() - w).max(area.x), ring.y, w, h)
}

/// Held upright with no hinge across the glass: where One hand is the one-handed arc.
fn upright(l: &Layout, area: Rect) -> bool {
    area.height > area.width && l.hinge.is_none()
}

/// The thumb One hand fans round: the person's choice, else the camera's side (the hand that
/// holds the phone there), else the right.
fn holding_hand(l: &Layout, a: &Arrangement, area: Rect) -> Side {
    let camera_side = |ring: Rect| if ring.mid_x() < area.mid_x() { Side::Left } else { Side::Right };
    a.hand.or(l.menu.or(l.stick.map(|s| s.clear)).map(camera_side)).unwrap_or(Side::Right)
}

/// How far across the glass the one-handed arc reaches, and how much taller than the flat
/// board's own shape it rises (its far keys bend inwards, so it needs the extra height to keep
/// them about square).
const ONE_HAND_ACROSS: f64 = 0.97;
const ONE_HAND_RISE: f64 = 1.1;

/// The one-handed sweep's shape: how far it bends, how far across it reaches (a share of the
/// glass), how much taller than square it stands, and the flat board's height over width.
#[derive(Debug, Clone, Copy)]
struct Sweep {
    bend: f64,
    reach: f64,
    rise: f64,
    shape: f64,
}

/// One hand, upright: the whole board joined into one block and bent round the holding
/// thumb's bottom corner, as one half of the thumb arc is (see [`fan`]), but across the whole
/// width. The bottom row runs flat along the bottom from the thumb; each row above bows round
/// it, so the keys the thumb reaches least (the far top corner) are pulled in along the arc.
fn one_thumb_arc(keys: &[PlacedKey], area: Rect, hand: Side, sweep: Sweep) -> Vec<PlacedKey> {
    let Some(all) = bounds(keys) else { return keys.to_vec() };
    if all.width <= 0.0 || area.height <= 0.0 {
        return keys.to_vec();
    }
    // Every key as the thumb's own half, with a "hinge" of no width at the far edge, so the
    // half's panel is the whole width.
    let as_one: Vec<PlacedKey> = keys.iter().map(|k| PlacedKey { side: hand, ..*k }).collect();
    let far_edge = if hand == Side::Right { area.x } else { area.max_x() };
    let wall = Rect::new(far_edge, area.y, 0.0, area.height);
    // As tall as the flat board's own shape at this width (so keys come out about square),
    // times `rise`.
    let across = sweep.reach / FAN_ACROSS;
    let rise = area.width * sweep.reach * sweep.shape * sweep.rise;
    let up = rise / (area.height * FAN_UP);
    fan(&as_one, area, Some(wall), across, up, sweep.bend)
        .into_iter()
        .zip(keys)
        .map(|(f, k)| PlacedKey { side: k.side, ..f })
        .collect()
}

/// How much of its panel a fanned half reaches, across and up, before it is made smaller:
/// nearly to the top, and most of the way across, leaving glass by the middle for the
/// trackpad.
const FAN_ACROSS: f64 = 0.85;
const FAN_UP: f64 = 0.97;
/// How far towards the full quarter-disc a half bends (0 flat, 1 the whole way). The whole way
/// shrinks the far corner's keys (5, 6, T, Y) too much; this pulls them in but keeps them big.
const FAN_BEND: f64 = 0.55;
/// Keys are this share of their cell, so turned neighbours never touch.
const FAN_KEY: f64 = 0.92;

/// The thumb-arc shape: each half bent into the quarter-circle a thumb sweeps.
///
/// Holding a phone or an open Duo in both hands, each thumb pivots near a bottom outer corner
/// and reaches comfortably along an arc: up the side to above Esc, round and down to the
/// bottom. The flat board's far inner top corner (5, T, 6, Y) is the stretch; the outer column
/// and the bottom row are easy. So each half's rectangle is bent into a quarter of an ellipse
/// round that corner (the "elliptical grid" map: square to disc, rows and columns kept). The
/// straight edges stay put, the far corner is pulled in along the arc, rows bow round the
/// thumb, and each key turns to follow its row. Key order never changes, so typing is still
/// by feel.
fn fan(keys: &[PlacedKey], area: Rect, hinge: Option<Rect>, across: f64, up: f64, bend: f64) -> Vec<PlacedKey> {
    let half = |s| bounds_of(keys.iter().filter(|k| k.side == s));
    // Each half's panel: either side of the hinge, or of the middle.
    let (left_end, right_start) = hinge.map_or((area.mid_x(), area.mid_x()), |h| (h.x, h.max_x()));
    let panel_width = |s| if s == Side::Left { left_end - area.x } else { area.max_x() - right_start };

    // Square to quarter-disc: (x, y) in 0..1 from the corner, out to the arc.
    // Part of the way there: `bend` (the curve slider; FAN_BEND unless changed).
    let disc = |x: f64, y: f64| {
        let (dx, dy) = (x * (1.0 - y * y / 2.0).sqrt(), y * (1.0 - x * x / 2.0).sqrt());
        (x + (dx - x) * bend, y + (dy - y) * bend)
    };

    keys.iter()
        .map(|key| {
            let Some(h) = half(key.side) else { return *key };
            let left = key.side == Side::Left;
            // Wider or taller (G+H, 1+0) stretch the arc, up to the panel's edges.
            let panel = panel_width(key.side);
            let (rx, ry) = ((panel * FAN_ACROSS * across).min(panel), (area.height * FAN_UP * up).min(area.height));
            // A point on the flat half to its place on the arc. Measured from the half's
            // bottom outer corner; that corner sits on the panel's.
            let bend = |p: Point| {
                let x = if left { p.x - h.x } else { h.max_x() - p.x } / h.width;
                let y = (h.max_y() - p.y) / h.height;
                let (bx, by) = disc(x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
                let corner_x = if left { area.x } else { area.max_x() };
                Point::new(corner_x + if left { bx * rx } else { -bx * rx }, area.max_y() - by * ry)
            };
            // The key's middle moves; its width and height follow how much the map stretches
            // there, and it turns with its row.
            let (w, ht) = (key.rect.width, key.rect.height);
            let c = Point::new(key.rect.mid_x(), key.rect.mid_y());
            let centre = bend(c);
            let (east, west) = (bend(Point::new(c.x + w / 2.0, c.y)), bend(Point::new(c.x - w / 2.0, c.y)));
            let (north, south) = (bend(Point::new(c.x, c.y - ht / 2.0)), bend(Point::new(c.x, c.y + ht / 2.0)));
            let (along, up) =
                (Point::new(east.x - west.x, east.y - west.y), Point::new(north.x - south.x, north.y - south.y));
            let angle = along.y.atan2(along.x);
            // Columns lean against the rows near the far corner, so a key's height is only the
            // part of its column square to its row.
            let width = along.x.hypot(along.y);
            let height = (along.x * up.y - along.y * up.x).abs() / width;
            let (nw, nh) = (width * FAN_KEY, height * FAN_KEY);
            // A long key turned near an edge pokes past it: slide it back on.
            let (sin, cos) = angle.sin_cos();
            let (hw, hh) = ((nw * cos.abs() + nh * sin.abs()) / 2.0, (nw * sin.abs() + nh * cos.abs()) / 2.0);
            // (max then min, not clamp: clamp stops the app on a NaN.)
            let x = centre.x.min(area.max_x() - hw).max(area.x + hw);
            let y = centre.y.min(area.max_y() - hh).max(area.y + hh);
            PlacedKey { rect: Rect::new(x - nw / 2.0, y - nh / 2.0, nw, nh), angle, ..*key }
        })
        .collect()
}

/// One space bar along the bottom, from the left thumb's to the right's: both space keys
/// become the same flat bar, so a thumb anywhere along it types a space.
fn joined_space(keys: Vec<PlacedKey>) -> Vec<PlacedKey> {
    let Some(both) = bounds_of(keys.iter().filter(|k| k.key == KeyId::Space)) else { return keys };
    // As tall as the space keys stand, sitting on the bottom of the lowest one.
    let height = keys.iter().filter(|k| k.key == KeyId::Space).map(|k| k.rect.height).fold(0.0, f64::max);
    let bar = Rect::new(both.x, both.max_y() - height, both.width, height);
    // One bar: the first space key stretched, the others gone (two on top of each other would
    // be one key shown twice).
    let mut first = true;
    keys.into_iter()
        .filter_map(|k| match k.key {
            KeyId::Space if first => {
                first = false;
                Some(PlacedKey { rect: bar, angle: 0.0, ..k })
            }
            KeyId::Space => None,
            _ => Some(k),
        })
        .collect()
}

/// Each half's space bar flat along the bottom and stretched to the hinge (`gap` short of
/// it), so the two read as one bar broken only by the fold.
fn space_to_hinge(keys: Vec<PlacedKey>, hinge: Rect, gap: f64) -> Vec<PlacedKey> {
    keys.into_iter()
        .map(|k| {
            if k.key != KeyId::Space {
                return k;
            }
            let (sin, cos) = k.angle.sin_cos();
            // The space key's footprint as it stands (turned), then flat to the hinge.
            let (w, h) = (k.rect.width * cos.abs() + k.rect.height * sin.abs(), k.rect.height);
            let (x0, x1) = (k.rect.mid_x() - w / 2.0, k.rect.mid_x() + w / 2.0);
            let (x, right) = if k.side == Side::Left { (x0, hinge.x - gap) } else { (hinge.max_x() + gap, x1) };
            let bottom = k.rect.mid_y() + (k.rect.width * sin.abs() + h * cos.abs()) / 2.0;
            PlacedKey { rect: Rect::new(x, bottom - h, (right - x).max(h), h), angle: 0.0, ..k }
        })
        .collect()
}

/// The board's four modes: the quick choices in Arrange, before any fine-tuning.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// One block, the halves touching (a bridge).
    Bridge,
    /// Two halves with glass between (that glass takes tiles: a trackpad, the Touch Bar).
    Split,
    /// The board on half the screen, by the right thumb; the other half is trackpad.
    OneHand,
    /// Keys as wide as the screen; hold the space bar (or any tile key) for the trackpad.
    Full,
    /// Hexagon keys in a honeycomb, each row half a key along from the last (good for
    /// sliding across letters); sized and moved like Bridge.
    Hex,
}

/// One hand: keys stay at least this share of full size.
const ONE_HAND_SMALLEST: f64 = 0.85;

/// Split halves start this many keys apart.
const SPLIT_GAP: f64 = 1.5;

/// What a mode means as plain settings: the arrangement with the mode's choices filled in.
/// The person's own size and tiles stay where the mode doesn't decide them.
fn with_mode(l: &Layout, area: Rect, a: &Arrangement) -> Arrangement {
    let Some(mode) = a.mode else { return *a };
    let board = l.board;
    match mode {
        Mode::Bridge => Arrangement { gap: Some(0.0), ..*a },
        Mode::Hex => Arrangement { gap: Some(0.0), fan: None, join_space: None, ..*a },
        Mode::Split => Arrangement { gap: Some(a.gap.filter(|g| *g > 0.5).unwrap_or(SPLIT_GAP)), ..*a },
        Mode::Full => Arrangement {
            gap: Some(0.0),
            scale: 1.0,
            width: Some(f64::MAX), // as wide and tall as the glass goes (`arrange` stops it there)
            height: Some(f64::MAX),
            dx: 0.0,
            dy: 0.0,
            fan: None,
            trackpad: Some(false),
            ..*a
        },
        // On an open Duo: the whole board, joined, on the right-hand panel (never across the
        // hinge), as big as that panel allows.
        Mode::OneHand if l.hinge.is_some_and(|h| h.height > h.width) => {
            let panel = l.hinge.map_or(area, |h| Rect::new(h.max_x(), area.y, area.max_x() - h.max_x(), area.height));
            let side = |s| bounds_of(l.keys.iter().filter(|k| k.side == s)).map_or(0.0, |b| b.width);
            let joined = side(Side::Left) + side(Side::Right);
            let fit = if joined > 0.0 { ((panel.width - 2.0 * WIDEN_MARGIN) / joined).min(1.0) } else { 1.0 };
            // Smaller than MIN_SCALE only by narrowing (keys keep a usable height).
            let scale = fit.max(MIN_SCALE);
            Arrangement {
                gap: Some(0.0),
                scale,
                width: Some(fit / scale),
                fan: None,
                dx: panel.mid_x() - board.mid_x(),
                dy: area.max_y() - l.pitch * 0.35 - (board.mid_y() + scale * board.height / 2.0),
                trackpad: Some(true),
                ..*a
            }
        }
        // Upright with no hinge: the one-handed arc (`one_thumb_arc`), joined, full size, with
        // the glass above it as trackpad.
        // (Moved where it's dragged: `dx`, `dy` stay.)
        Mode::OneHand if upright(l, area) => {
            Arrangement { gap: Some(0.0), scale: 1.0, width: None, height: None, fan: None, trackpad: Some(true), ..*a }
        }
        Mode::OneHand => {
            // About half the screen, but keys never below ONE_HAND_SMALLEST of full size: on a
            // narrow screen the board takes more than half rather than shrinking to slivers.
            let scale =
                if board.width > 0.0 { (area.width * 0.55 / board.width).clamp(ONE_HAND_SMALLEST, 1.0) } else { 1.0 };
            Arrangement {
                gap: Some(0.0),
                scale,
                width: None,
                fan: None,
                // Centred on the right half, down at the bottom (kept on the glass by `arrange`).
                dx: area.x + area.width * 0.75 - board.mid_x(),
                // A little glass under the bottom row, clear of the home bar's swipe.
                dy: area.max_y() - l.pitch * 0.35 - (board.mid_y() + scale * board.height / 2.0),
                trackpad: Some(true),
                ..*a
            }
        }
    }
}

/// A honeycomb row's height, in key widths: a hexagon `w` across (flat side to flat side) is
/// `2w/√3` tall, and rows interlock by a quarter of that, so each row is `√3/2 · w` below the
/// last.
pub const HEX_ROW: f64 = 0.866_025_403_784_438_6;

/// The keys re-laid as a honeycomb, about where they were. Each row of the board (keys whose
/// centres sit level) becomes a row of hexagons one `pitch` across, [`HEX_ROW`] · `pitch`
/// below the row above, centred on the board; a wide key (Shift, the space bar) takes as many
/// cells as it is keys wide. Rows sit a whole or half cell along, alternately, so they
/// interlock like a honeycomb.
///
/// Each key's rectangle is the part of its hexagon that's its alone: one cell wide, a row
/// tall. Those tile the glass with no overlap (like bricks), so a touch is always on exactly
/// one key; the app draws the hexagon round it, its points reaching into the rows above and
/// below (`Layout::hex`).
fn honeycomb(keys: &[PlacedKey], pitch: f64) -> Vec<PlacedKey> {
    let Some(all) = bounds(keys) else { return Vec::new() };
    // The board's rows, top to bottom: keys sorted by height, a new row wherever the next
    // key's centre sits more than half a key below the first key of the row.
    let mut sorted = keys.to_vec();
    sorted.sort_by(|a, b| a.rect.mid_y().total_cmp(&b.rect.mid_y()).then(a.rect.x.total_cmp(&b.rect.x)));
    let mut rows: Vec<Vec<PlacedKey>> = Vec::new();
    for k in sorted {
        match rows.last_mut() {
            Some(row) if k.rect.mid_y() - row[0].rect.mid_y() < pitch * 0.5 => row.push(k),
            _ => rows.push(vec![k]),
        }
    }
    let row_height = pitch * HEX_ROW;
    let top = all.mid_y() - row_height * rows.len() as f64 / 2.0;
    let mut out = Vec::with_capacity(keys.len());
    for (r, mut row) in rows.into_iter().enumerate() {
        row.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
        let cells = |k: &PlacedKey| (k.rect.width / pitch).round().max(1.0);
        let across: f64 = row.iter().map(cells).sum::<f64>() * pitch;
        // Centred, then snapped so odd rows sit half a cell along from even ones.
        let half = if r % 2 == 1 { pitch / 2.0 } else { 0.0 };
        let mut x = ((all.mid_x() - across / 2.0 - half) / pitch).round() * pitch + half;
        let y = top + r as f64 * row_height;
        for k in row {
            let w = cells(&k) * pitch;
            out.push(PlacedKey { rect: Rect::new(x, y, w, row_height), angle: 0.0, ..k });
            x += w;
        }
    }
    out
}

/// The bigger part of `r` on either side of an upright hinge.
fn off_hinge(r: Rect, h: Rect) -> Rect {
    let left = Rect::new(r.x, r.y, (h.x - r.x).max(0.0), r.height);
    let right = Rect::new(h.max_x(), r.y, (r.max_x() - h.max_x()).max(0.0), r.height);
    if left.width >= right.width { left } else { right }
}

/// The biggest part of `area` left beside `r`: below it, above it, or to either side.
fn beside(area: Rect, r: Rect) -> Rect {
    [
        Rect::new(area.x, r.max_y(), area.width, area.max_y() - r.max_y()),
        Rect::new(area.x, area.y, area.width, r.y - area.y),
        Rect::new(r.max_x(), area.y, area.max_x() - r.max_x(), area.height),
        Rect::new(area.x, area.y, r.x - area.x, area.height),
    ]
    .into_iter()
    .filter(|b| b.width > 0.0 && b.height > 0.0)
    .max_by(|a, b| (a.width * a.height).total_cmp(&(b.width * b.height)))
    .unwrap_or(area)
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

/// The box round a key as it stands, turned.
fn footprint(k: &PlacedKey) -> Rect {
    if k.angle == 0.0 {
        return k.rect;
    }
    let (s, c) = (k.angle.sin().abs(), k.angle.cos().abs());
    let (w, h) = (k.rect.width * c + k.rect.height * s, k.rect.width * s + k.rect.height * c);
    Rect::new(k.rect.mid_x() - w / 2.0, k.rect.mid_y() - h / 2.0, w, h)
}

fn bounds(keys: &[PlacedKey]) -> Option<Rect> {
    bounds_of(keys.iter())
}

fn bounds_of<'a>(keys: impl Iterator<Item = &'a PlacedKey>) -> Option<Rect> {
    keys.map(|k| k.rect).reduce(|a, b| a.union(&b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::Library;
    use crate::geometry::Size;
    use crate::keys::KeyId;
    use crate::layout::{self, Screen};
    use crate::tiles::Spot;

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

    /// The four corners of a key as drawn, turned by its angle.
    fn corners(k: &PlacedKey) -> [Point; 4] {
        let (c, (sin, cos)) = (Point::new(k.rect.mid_x(), k.rect.mid_y()), k.angle.sin_cos());
        let (w, h) = (k.rect.width / 2.0, k.rect.height / 2.0);
        [(-w, -h), (w, -h), (w, h), (-w, h)].map(|(x, y)| Point::new(c.x + x * cos - y * sin, c.y + x * sin + y * cos))
    }

    #[test]
    fn the_thumb_arc_keeps_every_key_on_the_glass_and_apart() {
        for (l, area) in [slab(), duo_open()] {
            let fanned = arrange(&l, area, true, &Arrangement { fan: Some(true), ..Arrangement::default() });
            assert_eq!(fanned.keys.len(), l.keys.len());
            for k in &fanned.keys {
                for c in corners(k) {
                    assert!(area.inset(-0.5, -0.5).contains(c), "{:?} off the glass at {c:?}", k.key);
                }
                // Apart: no key's centre or corner lands inside another.
                for o in fanned.keys.iter().filter(|o| o.key != k.key) {
                    let centre = Point::new(k.rect.mid_x(), k.rect.mid_y());
                    assert!(!o.contains(centre, 0.0), "{:?} sits on {:?}", k.key, o.key);
                }
            }
            // And a tap on a key's middle still finds that key.
            for k in &fanned.keys {
                let centre = Point::new(k.rect.mid_x(), k.rect.mid_y());
                assert!(k.contains(centre, 0.0));
            }
        }
    }

    #[test]
    fn the_thumb_arc_reaches_up_the_outer_edges_and_turns_keys_towards_the_thumb() {
        let (l, area) = duo_open();
        let fanned = arrange(&l, area, true, &Arrangement { fan: Some(true), ..Arrangement::default() });
        let key = |id: KeyId| *fanned.keys.iter().find(|k| k.key == id).unwrap();
        let (esc, t) = (key(KeyId::Esc), key(KeyId::T));
        assert!(esc.rect.mid_y() < t.rect.mid_y(), "the outer top key is the highest");
        assert!(esc.rect.mid_x() < t.rect.mid_x());
        // The far corner comes in, but its keys stay big enough to hit: none shorter than
        // three quarters of the flat board's key.
        for (flat, bent) in l.keys.iter().zip(&fanned.keys) {
            let short = |k: &PlacedKey| k.rect.width.min(k.rect.height);
            assert!(short(bent) >= 0.75 * short(flat), "{:?} shrank to {}", flat.key, short(bent));
        }
        // The halves mirror: the left leans one way, the right the other.
        assert!(key(KeyId::C).angle * key(KeyId::M).angle < 0.0);
    }

    #[test]
    fn the_one_thumb_sweep_moves_where_its_dragged_and_stays_on_the_glass() {
        let lib = Library::builtin();
        let screen = Screen { size: Size::new(540.0, 720.0), points_per_mm: 6.0, hinge: None };
        // (The camera at the top right: its ring makes the closed Duo's board a sweep.)
        let l = layout::layout(lib.board("duo-closed").unwrap(), &screen, &[Rect::new(470.0, 8.0, 40.0, 40.0)]);
        let area = Rect::new(0.0, 0.0, 540.0, 720.0);
        for mode in [None, Some(Mode::OneHand)] {
            let at = |dx: f64, dy: f64| {
                arrange(&l, area, true, &Arrangement { mode, dx, dy, ..Arrangement::default() }).board
            };
            let (still, up, right) = (at(0.0, 0.0), at(0.0, -120.0), at(30.0, 0.0));
            assert!(
                (up.y - (still.y - 120.0)).abs() < 1e-6,
                "{mode:?}: up, as far as it was dragged: {still:?} {up:?}"
            );
            assert!(right.x >= still.x, "{mode:?}: towards the right, as far as the glass allows");
            // Never off the glass, however far it's dragged.
            let far = at(900.0, -2000.0);
            assert!(far.x >= area.x - 1e-6 && far.max_x() <= area.max_x() + 1e-6 && far.y >= area.y - 1e-6);
        }
    }

    #[test]
    fn hex_lays_every_key_in_an_interlocking_honeycomb_that_scales_and_moves() {
        for (l, area) in [slab(), duo_open()] {
            let hex = arrange(&l, area, true, &Arrangement { mode: Some(Mode::Hex), ..Arrangement::default() });
            assert!(hex.hex && !l.hex, "only Hex draws hexagons");
            // Every key is there, flat, and no two overlap: a touch is on one key only.
            assert_eq!(hex.keys.len(), l.keys.len());
            for (i, a) in hex.keys.iter().enumerate() {
                assert_eq!(a.angle, 0.0);
                for b in &hex.keys[i + 1..] {
                    let inner = a.rect.inset(0.01, 0.01);
                    assert!(!inner.intersects(&b.rect), "{:?} overlaps {:?}", a.key, b.key);
                }
                let centre = Point::new(a.rect.mid_x(), a.rect.mid_y());
                assert_eq!(hex.zone_at(centre), crate::layout::Zone::Key(a.key));
            }
            // Rows are a honeycomb row apart, and each sits half a key along from the last.
            let [q, a, z] =
                [KeyId::Q, KeyId::A, KeyId::Z].map(|id| hex.keys.iter().find(|k| k.key == id).unwrap().rect);
            let w = q.width;
            assert!(((a.y - q.y) - w * HEX_ROW).abs() < 1e-6, "rows interlock");
            let along = |x: f64| ((x / w).rem_euclid(1.0) * 2.0).round() / 2.0 % 1.0;
            assert!((along(a.x - q.x) - 0.5).abs() < 1e-6, "A is half a key along from Q");
            assert!((along(z.x - a.x) - 0.5).abs() < 1e-6, "Z is half a key along from A");
            // Smaller and moved like any board, and kept on the glass.
            let small = Arrangement { mode: Some(Mode::Hex), scale: 0.7, dx: -40.0, ..Arrangement::default() };
            let moved = arrange(&l, area, true, &small);
            assert!(moved.board.width < hex.board.width * 0.75);
            assert!(moved.board.mid_x() < hex.board.mid_x());
            assert!(area.contains(Point::new(moved.board.x, moved.board.y)));
        }
        // The rows of buttons become honeycomb clusters: in their tile, none overlapping.
        let (l, area) = slab();
        let tiles = Tiles::default().with(Spot::Above, Some(Tile::Media));
        let hex = arrange(&l, area, true, &Arrangement { mode: Some(Mode::Hex), tiles, ..Arrangement::default() });
        let media = hex.tiles.iter().find(|t| t.tile == Tile::Media).expect("the media row");
        assert!(!media.buttons.is_empty());
        for (i, b) in media.buttons.iter().enumerate() {
            assert!(media.rect.inset(-0.01, -0.01).contains(Point::new(b.rect.x, b.rect.y)));
            assert!(media.buttons[i + 1..].iter().all(|o| !b.rect.inset(0.01, 0.01).intersects(&o.rect)));
            assert!((b.rect.height - b.rect.width * HEX_ROW).abs() < 1e-6, "a hexagon's own part");
        }
    }

    #[test]
    fn the_thumb_arc_can_join_the_space_bars_into_one() {
        let (l, area) = slab();
        let a = Arrangement { fan: Some(true), join_space: Some(true), ..Arrangement::default() };
        let joined = arrange(&l, area, true, &a);
        let spaces: Vec<_> = joined.keys.iter().filter(|k| k.key == KeyId::Space).collect();
        assert!(spaces.len() == 1 && spaces[0].angle == 0.0, "one bar, the second space key gone");
        let bar = spaces[0].rect;
        // From one thumb to the other, and no other key's middle lands on it.
        assert!(joined.zone_at(Point::new(bar.mid_x(), bar.mid_y())) == crate::layout::Zone::Key(KeyId::Space));
        for k in joined.keys.iter().filter(|k| k.key != KeyId::Space) {
            assert!(!bar.contains(Point::new(k.rect.mid_x(), k.rect.mid_y())), "{:?} is on the space bar", k.key);
        }
        // Across the open Duo's hinge it stays one each.
        let (d, darea) = duo_open();
        let split = arrange(&d, darea, true, &a);
        let s: Vec<_> = split.keys.iter().filter(|k| k.key == KeyId::Space).collect();
        assert_ne!(s[0].rect, s[1].rect);
    }

    #[test]
    fn keys_can_be_made_taller_and_the_arc_can_fill_the_screen() {
        let (l, area) = slab();
        let tall = arrange(&l, area, false, &Arrangement { height: Some(3.0), ..Arrangement::default() });
        assert!(tall.board.height > l.board.height * 1.1, "taller");
        assert!((tall.board.width - l.board.width).abs() < 1e-6, "no wider");
        assert!(tall.board.y >= area.y - 1e-9 && tall.board.max_y() <= area.max_y() + 1e-9, "on the glass");
        // The arc stretched both ways reaches across its half and up to the top.
        let arc = Arrangement { fan: Some(true), width: Some(3.0), height: Some(3.0), ..Arrangement::default() };
        let big = arrange(&l, area, false, &arc);
        let plain = arrange(&l, area, false, &Arrangement { fan: Some(true), ..Arrangement::default() });
        let area_of = |l: &Layout| l.keys.iter().map(|k| k.rect.width * k.rect.height).sum::<f64>();
        assert!(area_of(&big) > area_of(&plain) * 1.1, "bigger keys over more of the glass");
        assert!(side(&big, Side::Left).max_x() > side(&plain, Side::Left).max_x(), "reaches further across");
        assert!(big.board.y <= area.y + area.height * 0.05);
    }

    #[test]
    fn strips_stop_short_of_the_menu_button() {
        let strip = Rect::new(0.0, 0.0, 800.0, 40.0);
        let left = tiles::clear_of(strip, Rect::new(-10.0, -10.0, 60.0, 60.0)).unwrap();
        assert_eq!((left.x, left.max_x()), (50.0, 800.0));
        let right = tiles::clear_of(strip, Rect::new(760.0, 0.0, 60.0, 60.0)).unwrap();
        assert_eq!((right.x, right.max_x()), (0.0, 760.0));
        let column = Rect::new(0.0, 0.0, 40.0, 400.0);
        assert_eq!(tiles::clear_of(column, Rect::new(0.0, -10.0, 50.0, 60.0)).unwrap().y, 50.0);
        assert_eq!(tiles::clear_of(strip, Rect::new(0.0, 100.0, 10.0, 10.0)), Some(strip), "apart: untouched");
    }

    #[test]
    fn the_four_modes() {
        let (l, area) = slab();
        let mode = |m| arrange(&l, area, true, &Arrangement { mode: Some(m), ..Arrangement::default() });
        // Bridge: one block. Split: glass between, filled with a trackpad.
        assert!(halves_gap(&mode(Mode::Bridge)).unwrap() < 1e-6);
        let split = mode(Mode::Split);
        assert!((halves_gap(&split).unwrap() - SPLIT_GAP).abs() < 1e-6);
        // (Wide enough apart for a trackpad between: on this short screen, two keys.)
        let wider = Arrangement { mode: Some(Mode::Split), gap: Some(2.0), ..Arrangement::default() };
        assert!(arrange(&l, area, true, &wider).tiles.iter().any(|t| t.spot == Spot::Between));
        // One hand: on the right half, the left half is trackpad.
        let one = mode(Mode::OneHand);
        assert!(one.board.max_x() > area.mid_x() && one.board.mid_x() > area.mid_x(), "on the right");
        assert!(one.pitch >= l.pitch * ONE_HAND_SMALLEST - 1e-9, "keys never slivers");
        assert!(one.trackpad.iter().any(|t| t.x <= area.x + EDGE + 1.0 && t.width > area.width * 0.4));
        // Full: as wide as the glass, no trackpad areas (hold space instead).
        let full = mode(Mode::Full);
        assert!(full.board.width > l.board.width && full.board.width >= area.width - 2.0 * WIDEN_MARGIN - 1.0);
        assert!(full.trackpad.is_empty());
    }

    #[test]
    fn one_hand_on_the_open_duo_sits_whole_on_the_right_panel_with_no_sliver_between() {
        let (l, area) = duo_open();
        let hinge = l.hinge.unwrap();
        let one = arrange(&l, area, true, &Arrangement { mode: Some(Mode::OneHand), ..Arrangement::default() });
        assert!(one.keys.iter().all(|k| k.rect.x >= hinge.max_x()), "every key on the right panel");
        assert!(one.tiles.iter().all(|t| t.spot != Spot::Between), "no useless gap to fill");
        assert!(
            one.trackpad.iter().any(|t| t.max_x() <= hinge.x + 1.0 && t.width > 300.0),
            "the left panel is trackpad"
        );
    }

    #[test]
    fn one_space_bar_on_the_open_duo_runs_to_the_hinge_from_both_sides() {
        let (l, area) = duo_open();
        let h = l.hinge.unwrap();
        let a = Arrangement { fan: Some(true), join_space: Some(true), ..Arrangement::default() };
        let joined = arrange(&l, area, true, &a);
        let spaces: Vec<_> = joined.keys.iter().filter(|k| k.key == KeyId::Space).collect();
        assert_eq!(spaces.len(), 2, "one each side: no key on the hinge");
        for s in spaces {
            assert!(!s.rect.intersects(&h) && s.angle == 0.0);
            let near = if s.side == Side::Left { h.x - s.rect.max_x() } else { s.rect.x - h.max_x() };
            assert!(near < l.pitch * 0.2, "reaches the hinge");
        }
    }

    #[test]
    fn the_stick_can_be_shown_dragged_anywhere_and_hidden() {
        let (l, area) = duo_open();
        assert!(l.stick.is_none(), "the open board has none of its own");
        let shown = arrange(&l, area, true, &Arrangement { stick: Some(true), ..Arrangement::default() });
        let s = shown.stick.expect("shown");
        assert!(area.inset(s.ring, s.ring).contains(s.centre), "the whole ring on the glass");
        // Dragged onto the keys (G's spot, as shares of the area): inside its ring it wins
        // over the key underneath.
        let g = l.keys.iter().find(|k| k.key == KeyId::G).unwrap().rect;
        let at = Point::new(g.mid_x(), g.mid_y());
        let share = Point::new((at.x - area.x) / area.width, (at.y - area.y) / area.height);
        let on_g = Arrangement { stick: Some(true), stick_at: Some(share), ..Arrangement::default() };
        let moved = arrange(&l, area, true, &on_g);
        assert!(moved.stick.unwrap().centre.distance(at) < 1e-9);
        assert_eq!(moved.zone_at(at), crate::layout::Zone::Stick);
        // Dragged into the top bar or off the edge: it stops with its whole ring on the glass.
        let up = arrange(&l, area, true, &Arrangement { stick_at: Some(Point::new(-1.0, -1.0)), ..on_g });
        let s = up.stick.unwrap();
        assert!(s.centre.y - s.ring >= area.y - 1e-9 && s.centre.x - s.ring >= area.x - 1e-9);
        // Hidden: gone, and G is a key again.
        let hidden = arrange(&l, area, true, &Arrangement { stick: Some(false), ..on_g });
        assert!(hidden.stick.is_none());
        assert_eq!(hidden.zone_at(at), crate::layout::Zone::Key(KeyId::G));
    }

    /// The Duo opened flat: the split board, a half each side of the hinge.
    #[test]
    fn upright_on_the_closed_duo_keys_and_buttons_keep_off_the_camera_menu() {
        // Upright, the camera is at the top: Full screen and the arc fill the glass, so they
        // must step down below the menu ring; and a function row well below the ring keeps
        // all its keys.
        let lib = Library::builtin();
        let screen = Screen { size: Size::new(540.0, 720.0), points_per_mm: 6.0, hinge: None };
        let camera = Rect::new(250.0, 8.0, 40.0, 40.0);
        let l = layout::layout(lib.board("duo-closed").unwrap(), &screen, &[camera]);
        let menu = l.menu.expect("a menu ring round the camera");
        let area = Rect::new(0.0, 0.0, 540.0, 720.0);
        let off = |a: &Layout| a.keys.iter().all(|k| !k.rect.intersects(&menu));
        let full = arrange(&l, area, true, &Arrangement { mode: Some(Mode::Full), ..Arrangement::default() });
        assert!(off(&full), "Full screen clear of the ring");
        // (Below the ring and the status iOS draws under it, which keys keep clear of too.)
        assert!(full.board.height > area.height * 0.65, "and still most of the glass");
        let arc = Arrangement { fan: Some(true), width: Some(3.0), height: Some(3.0), ..Arrangement::default() };
        assert!(off(&arrange(&l, area, true, &arc)), "the stretched arc clear of the ring");
        // The function row above the keys: every key from esc to F12.
        let tiles = Tiles::default().with(Spot::Above, Some(Tile::TouchBar));
        let bar = arrange(&l, area, true, &Arrangement { tiles, ..Arrangement::default() });
        let row = bar.tiles.iter().find(|t| t.tile == Tile::TouchBar).expect("a function row");
        assert_eq!(row.buttons.len(), 13, "esc and F1 to F12");
        assert!(row.buttons.iter().all(|b| !b.rect.intersects(&menu)));
    }

    /// The closed Duo held upright, the camera at the top right.
    fn closed_upright() -> (Layout, Rect) {
        let lib = Library::builtin();
        let screen = Screen { size: Size::new(540.0, 720.0), points_per_mm: 6.0, hinge: None };
        let camera = Rect::new(440.0, 8.0, 40.0, 40.0);
        (layout::layout(lib.board("duo-closed").unwrap(), &screen, &[camera]), Rect::new(0.0, 0.0, 540.0, 720.0))
    }

    #[test]
    fn one_hand_upright_is_the_whole_board_fanned_round_the_holding_thumb() {
        let (l, area) = closed_upright();
        let one = arrange(&l, area, true, &Arrangement { mode: Some(Mode::OneHand), ..Arrangement::default() });
        let at = |k: KeyId| one.keys.iter().find(|p| p.key == k).expect("every key is still there").rect;
        // Every key on the glass (the two space keys one bar), full width, along the bottom,
        // well clear of the island.
        assert_eq!(one.keys.len(), l.keys.len() - 1);
        assert!(one.keys.iter().all(|k| area.contains(Point::new(k.rect.mid_x(), k.rect.mid_y()))));
        assert!(one.board.width > area.width * 0.9, "full width: {}", one.board.width);
        assert!(one.board.y > area.height * 0.4, "the bottom part: {}", one.board.y);
        let island = one.island.expect("an island round the camera");
        assert!(one.keys.iter().all(|k| !k.rect.intersects(&island)));
        // The camera is on the right, so it's the right thumb: P is nearer the corner than Q,
        // and the far top-left keys turn round the arc.
        assert!(at(KeyId::P).mid_x() > at(KeyId::Q).mid_x());
        assert!(one.keys.iter().any(|k| k.angle.abs() > 0.15), "rows bow round the thumb");
        // Keys stay a usable size: none narrower than two-thirds of its flat self.
        for (bent, flat) in one.keys.iter().zip(&l.keys).filter(|(k, _)| k.key != KeyId::Space) {
            assert!(bent.rect.width > flat.rect.width * 0.66, "{:?}", bent.key);
        }
        // The far top corner is the one that bends: Esc for the right thumb, Backspace for
        // the left. (Key order never changes, so typing stays by feel.)
        let turn = |a: &Layout, k: KeyId| a.keys.iter().find(|p| p.key == k).unwrap().angle.abs();
        assert!(turn(&one, KeyId::Esc) > turn(&one, KeyId::Backspace) + 0.1);
        let left = Arrangement { mode: Some(Mode::OneHand), hand: Some(Side::Left), ..Arrangement::default() };
        let left = arrange(&l, area, true, &left);
        assert!(turn(&left, KeyId::Backspace) > turn(&left, KeyId::Esc) + 0.1);
        // Sideways it's still the smaller board by the right thumb (no room for an arc).
        let wide = Rect::new(0.0, 0.0, 720.0, 540.0);
        let side = arrange(&l, wide, true, &Arrangement { mode: Some(Mode::OneHand), ..Arrangement::default() });
        assert!(side.keys.iter().all(|k| k.angle == 0.0));
    }

    #[test]
    fn the_sweep_keeps_keys_about_square_and_follows_the_curve_and_reach_sliders() {
        let (l, area) = closed_upright();
        let letters =
            |a: &Layout| -> Vec<Rect> { a.keys.iter().filter(|k| k.key.name().len() == 1).map(|k| k.rect).collect() };
        // Even with the keys stretched tall by hand first, no letter is more than a bit taller
        // than it is wide.
        let tall = Arrangement { height: Some(3.0), ..Arrangement::default() };
        let swept = arrange(&l, area, true, &tall);
        let aspect = |r: &Rect| r.height / r.width;
        let mean = letters(&swept).iter().map(aspect).sum::<f64>() / letters(&swept).len() as f64;
        assert!(mean < 1.45, "about square: {mean}");
        let plain = arrange(&l, area, true, &Arrangement::default());
        let as_is = letters(&plain).iter().map(aspect).sum::<f64>() / letters(&plain).len() as f64;
        assert!(as_is < 1.2, "as it comes, nearly square: {as_is}");
        // Curve 0: flat rows, nothing turned. Reach 0.6: a narrower sweep by the thumb.
        let flat = arrange(&l, area, true, &Arrangement { curve: Some(0.0), ..Arrangement::default() });
        assert!(flat.keys.iter().all(|k| k.angle.abs() < 1e-6));
        let near = arrange(&l, area, true, &Arrangement { reach: Some(0.6), ..Arrangement::default() });
        assert!(near.board.width < swept.board.width * 0.8 && near.board.max_x() > area.max_x() - 20.0);
    }

    #[test]
    fn upright_on_the_closed_duo_the_arc_is_one_sweep_never_split_halves() {
        let (l, area) = closed_upright();
        let one = arrange(&l, area, true, &Arrangement { mode: Some(Mode::OneHand), ..Arrangement::default() });
        // Untouched, with the thumb arc, even with Split chosen: the same one-handed sweep.
        let fan = Arrangement { fan: Some(true), ..Arrangement::default() };
        let split = Arrangement { mode: Some(Mode::Split), fan: Some(true), ..Arrangement::default() };
        for a in [Arrangement::default(), fan, split] {
            let keys = arrange(&l, area, true, &a).keys;
            assert_eq!(keys.len(), one.keys.len());
            for (k, o) in keys.iter().zip(&one.keys) {
                assert!(
                    k.key == o.key && (k.rect.x - o.rect.x).abs() < 1e-6 && (k.rect.y - o.rect.y).abs() < 1e-6,
                    "{a:?}"
                );
            }
        }
        // Choosing a flat board still gives a flat board.
        let bridge = arrange(&l, area, true, &Arrangement { mode: Some(Mode::Bridge), ..Arrangement::default() });
        assert!(bridge.keys.iter().all(|k| k.angle == 0.0));
    }

    #[test]
    fn rows_and_the_trackpad_keep_clear_of_the_cameras_status() {
        let (l, area) = closed_upright();
        let ring = l.menu.expect("a ring round the camera");
        let tiles = Tiles::default().with(Spot::Above, Some(Tile::Gestures));
        // The keys down at the bottom, so the row above them is below the status.
        let a = Arrangement { mode: Some(Mode::Bridge), tiles, dy: 400.0, ..Arrangement::default() };
        let laid = arrange(&l, area, true, &a);
        let above: Vec<_> = laid.tiles.iter().filter(|t| t.spot == Spot::Above).collect();
        assert!(above.len() == 2, "the gesture row, then the trackpad: {above:?}");
        let status = laid.keep_clear.expect("the island and status kept clear");
        assert!(above.iter().all(|t| !t.rect.intersects(&status)), "clear of the camera's column");
        // The row, by the keys and under the status, keeps the whole width; the trackpad
        // beyond it stops short of the status.
        assert!(above[0].rect.width > area.width * 0.9, "{:?}", above[0].rect);
        assert!(above[1].rect.max_x() <= ring.x);
    }

    #[test]
    fn sideways_on_the_closed_duo_the_cameras_column_is_a_trackpad_above_its_status() {
        let lib = Library::builtin();
        let screen = Screen { size: Size::new(720.0, 540.0), points_per_mm: 6.0, hinge: None };
        let camera = Rect::new(668.0, 486.0, 40.0, 40.0);
        let l = layout::layout(lib.board("duo-closed").unwrap(), &screen, &[camera]);
        let area = Rect::new(0.0, 0.0, 720.0, 540.0);
        let ring = l.menu.expect("a ring round the camera");
        let laid = arrange(&l, area, true, &Arrangement::default());
        // The island is the ring itself, condensed; every key is left of the camera's column.
        assert_eq!(laid.island, Some(ring));
        assert!(laid.keys.iter().all(|k| k.rect.max_x() <= ring.x), "keys clear of the column");
        // Along the column: a trackpad, standing upright, that stops above the status.
        let pad = laid.tiles.iter().find(|t| t.spot == Spot::Right).expect("a trackpad in the column");
        assert_eq!(pad.tile, Tile::Trackpad);
        assert!(pad.rect.height > pad.rect.width * 2.0, "upright: {:?}", pad.rect);
        assert!(pad.rect.max_y() <= status_by(ring, area).y, "above the status");
    }

    #[test]
    fn the_island_wraps_the_camera() {
        let (l, area) = closed_upright();
        let ring = l.menu.expect("a ring round the camera");
        let home = arrange(&l, area, true, &Arrangement::default()).island.expect("an island");
        // Round the camera, as tall as its ring, reaching towards the middle.
        assert!(home.contains_rect(&ring.inset(0.5, 0.5)));
        assert!(home.width > ring.width * 2.0 && home.mid_x() < ring.mid_x());
        // No camera ring, no island.
        let (open, open_area) = duo_open();
        assert!(arrange(&open, open_area, true, &Arrangement::default()).island.is_none());
    }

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
        // Pulled apart: wider, out towards the outer edges, still hugging the hinge and on the glass.
        let wide = arrange(&l, area, true, &Arrangement { width: Some(1.5), ..Arrangement::default() });
        let (wl, wr) = (side(&wide, Side::Left), side(&wide, Side::Right));
        assert!(wl.width > left.width * 1.1 && wr.width > right.width * 1.1, "wider: {} vs {}", wl.width, left.width);
        assert!((wl.max_x() - left.max_x()).abs() < 1e-6 && (wr.x - right.x).abs() < 1e-6);
        assert!(wl.x >= area.x && wr.max_x() <= area.max_x());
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

#[cfg(test)]
mod odd_sizes {
    use super::*;
    use crate::dsl::Library;
    use crate::geometry::Size;
    use crate::layout::{self, Screen};

    /// Mid-fold or mid-turn the window can be any size, even nothing. Every board in every
    /// shape must survive that without stopping the app (closing the Duo with the thumb arc
    /// on once froze it).
    #[test]
    fn no_screen_size_stops_the_app() {
        let lib = Library::builtin();
        let sizes = [
            (540.0, 720.0),
            (720.0, 540.0),
            (0.0, 0.0),
            (1.0, 1.0),
            (540.0, 0.0),
            (0.0, 720.0),
            (100.0, 700.0),
            (60.0, 60.0),
        ];
        for name in ["duo-closed", "split", "iphone-landscape"] {
            for (w, h) in sizes {
                for camera in [vec![], vec![Rect::new(250.0, 8.0, 40.0, 40.0)]] {
                    let screen = Screen { size: Size::new(w, h), points_per_mm: 6.0, hinge: None };
                    let l = layout::layout(lib.board(name).unwrap(), &screen, &camera);
                    for area in [Rect::new(0.0, 54.0, w, h - 54.0), Rect::new(0.0, 0.0, w, h), Rect::default()] {
                        for fan in [None, Some(true)] {
                            for mode in
                                [None, Some(Mode::Full), Some(Mode::OneHand), Some(Mode::Split), Some(Mode::Hex)]
                            {
                                let stretched = Arrangement {
                                    fan,
                                    mode,
                                    width: Some(3.0),
                                    height: Some(3.0),
                                    ..Arrangement::default()
                                };
                                for a in
                                    [stretched, Arrangement { join_space: Some(true), stick: Some(true), ..stretched }]
                                {
                                    arrange(&l, area, true, &a);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
