//! `Keyboard`: the board on screen, as Swift sees it.
//!
//! The app tells it the screen (size, hinge, camera cutouts) and every touch; it answers with
//! the events to send and whether the picture changed. The app draws `picture()` and nothing
//! else: key positions, legends and colours all come from the board and theme files through
//! the core.
//!
//! Behind it: `layout::layout` places the keys, `input::reduce` handles front touches,
//! `rearpad::reduce` handles the open Duo's back screen, and `gestures` turns two-handed
//! spreads into layer switches or hotkeys.

use crate::{Event, Frame};
use myboard_core::arrange::{self, Arrangement as Arranged, Mode as ArrangeMode};
use myboard_core::bubbles::{Bubble, BubbleKind};
use myboard_core::dsl::{Board, Library, Posture as CorePosture, ReserveArea, Side};
use myboard_core::face;
use myboard_core::geometry::{Point, Rect, Size};
use myboard_core::gestures::{self, Gestures};
use myboard_core::glide::{self, Words};
use myboard_core::handles::{self, Grab};
use myboard_core::holds;
use myboard_core::input::{self, InputState, Mode, Output, Phase, Tuning};
use myboard_core::keys::{KeyId, Modifiers};
use myboard_core::layout::{self, Layout, Zone};
use myboard_core::rearpad::{self, RearConfig, RearEvent, RearOutput, RearState, Thumbs};
use myboard_core::theme::{Color, Theme};
use myboard_core::tiles::{Spot, Tile, Tiles};
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};

/// How the device is held; picks the board (see `style/boards/index.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum Posture {
    Slab,
    OneHanded,
    DuoOpen,
    DuoClosed,
    DuoThumbs,
    Pad,
}

impl From<Posture> for CorePosture {
    fn from(p: Posture) -> CorePosture {
        match p {
            Posture::Slab => CorePosture::Slab,
            Posture::OneHanded => CorePosture::OneHanded,
            Posture::DuoOpen => CorePosture::DuoOpen,
            Posture::DuoClosed => CorePosture::DuoClosed,
            Posture::DuoThumbs => CorePosture::DuoThumbs,
            Posture::Pad => CorePosture::Pad,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TouchPhase {
    Began,
    Moved,
    Ended,
    Cancelled,
}

impl From<TouchPhase> for Phase {
    fn from(p: TouchPhase) -> Phase {
        match p {
            TouchPhase::Began => Phase::Began,
            TouchPhase::Moved => Phase::Moved,
            TouchPhase::Ended => Phase::Ended,
            TouchPhase::Cancelled => Phase::Cancelled,
        }
    }
}

/// The screen the board goes on, in points.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ScreenInfo {
    pub width: f64,
    pub height: f64,
    pub points_per_mm: f64,
    /// The open Duo's hinge (iOS reports it as a `.division` region).
    pub hinge: Option<Frame>,
    /// Camera cutouts (`.occlusion` regions): keys stay clear of these, and only these.
    pub cutouts: Vec<Frame>,
}

/// How the person arranged the board for one posture (moved, resized, split or joined,
/// trackpad areas on or off). The app saves it and hands it back on the next launch.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Arrangement {
    /// Size, 0.5 to 1 (1 is the board file's size).
    pub scale: f64,
    /// Moved this far, points.
    pub dx: f64,
    pub dy: f64,
    /// Key widths between the halves: `None` as the board file has it, 0 joined.
    pub gap: Option<f64>,
    /// Trackpad areas in the free glass round the keys: `None` as the board file has it.
    pub trackpad: Option<bool>,
    /// Keys narrower (down to 0.5) or wider (as far as the glass goes) than the board file
    /// has them; `None` is as it has them.
    #[uniffi(default = None)]
    pub width: Option<f64>,
    /// The thumb-arc shape: each half bent round its thumb. `None` is flat.
    #[uniffi(default = None)]
    pub fan: Option<bool>,
    /// With the thumb arc, one space bar joining the halves (not across a hinge).
    #[uniffi(default = None)]
    pub join_space: Option<bool>,
    /// The pointing stick shown or hidden; `None` as the board has it.
    #[uniffi(default = None)]
    pub stick: Option<bool>,
    /// Where the stick was dragged to, as shares (0 to 1) of `Picture.area` across and down,
    /// so it stays put when the screen turns; `None` where the board puts it.
    #[uniffi(default = None)]
    pub stick_x: Option<f64>,
    #[uniffi(default = None)]
    pub stick_y: Option<f64>,
    /// What each spot of free glass holds (`tiles.rs`); `None` is a trackpad (or nothing, with
    /// trackpad areas off).
    #[uniffi(default = None)]
    pub tile_above: Option<TileKind>,
    #[uniffi(default = None)]
    pub tile_below: Option<TileKind>,
    #[uniffi(default = None)]
    pub tile_left: Option<TileKind>,
    #[uniffi(default = None)]
    pub tile_right: Option<TileKind>,
    #[uniffi(default = None)]
    pub tile_between: Option<TileKind>,
    /// More pieces after each spot's first, in order (the last drop off first when there's
    /// no room): gesture keys with a square of trackpad under them, say. At most two more.
    #[uniffi(default = [])]
    pub then_above: Vec<TileKind>,
    #[uniffi(default = [])]
    pub then_below: Vec<TileKind>,
    #[uniffi(default = [])]
    pub then_left: Vec<TileKind>,
    #[uniffi(default = [])]
    pub then_right: Vec<TileKind>,
    #[uniffi(default = [])]
    pub then_between: Vec<TileKind>,
    /// Bridge, split, one hand or full screen; `None` as arranged by hand.
    #[uniffi(default = None)]
    pub mode: Option<BoardMode>,
    /// Keys shorter or taller than the board file has them (1+0 changes it); `None` is as it
    /// has them.
    #[uniffi(default = None)]
    pub height: Option<f64>,
    /// One hand, upright: the left thumb (`true`) or the right (`false`); `None` is the
    /// camera's side.
    #[uniffi(default = None)]
    pub left_hand: Option<bool>,
    /// The bubbles floating over the glass (core/src/bubbles.rs), at most three.
    #[uniffi(default = [])]
    pub bubbles: Vec<BubbleSpec>,
    /// The curve slider: how far the arc bends, 0 (flat) to 1; `None` as designed.
    #[uniffi(default = None)]
    pub curve: Option<f64>,
    /// The reach slider: how far across the glass the one-handed sweep goes, 0.5 to 1;
    /// `None` as designed.
    #[uniffi(default = None)]
    pub reach: Option<f64>,
}

/// A bubble as saved: what it does and where its middle is, as shares (0 to 1) of
/// `Picture.area` across and down. `mods` is the modifiers' bits (1 Ctrl, 2 Shift, 4 Alt,
/// 8 Cmd), for a modifier bubble; a Fingers bubble has `fingers` true and `mods` 0.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct BubbleSpec {
    pub fingers: bool,
    pub mods: u8,
    pub x: f64,
    pub y: f64,
}

impl BubbleSpec {
    fn kind(self) -> BubbleKind {
        if self.fingers {
            BubbleKind::Fingers
        } else {
            BubbleKind::Mods(Modifiers::from_bits(self.mods).unwrap_or(Modifiers::NONE))
        }
    }
}

/// A bubble on screen: where, a word for it ("ctrl alt", "3"), and whether it's lit (its
/// keys locked on, or held).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BubbleView {
    pub frame: Frame,
    pub fingers: bool,
    pub label: String,
    pub lit: bool,
}

/// The modifiers' symbols in the Mac's order, for a bubble's face ("⌃⌥").
fn mods_word(m: Modifiers) -> String {
    [(Modifiers::CONTROL, "⌃"), (Modifiers::OPTION, "⌥"), (Modifiers::SHIFT, "⇧"), (Modifiers::COMMAND, "⌘")]
        .iter()
        .filter(|(b, _)| m.contains(*b))
        .map(|(_, s)| *s)
        .collect()
}

/// A new bubble, placed down the side of the glass after the others.
#[uniffi::export]
pub fn new_bubble(fingers: bool, mods: u8, others: u32) -> BubbleSpec {
    let at = myboard_core::bubbles::new_spot(others as usize);
    BubbleSpec { fingers, mods, x: at.x, y: at.y }
}

/// The board's modes, or styles (`arrange.rs` `Mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum BoardMode {
    Bridge,
    Split,
    OneHand,
    Full,
    /// Hexagon keys in a honeycomb.
    Hex,
}

impl From<BoardMode> for ArrangeMode {
    fn from(m: BoardMode) -> ArrangeMode {
        match m {
            BoardMode::Bridge => ArrangeMode::Bridge,
            BoardMode::Split => ArrangeMode::Split,
            BoardMode::OneHand => ArrangeMode::OneHand,
            BoardMode::Full => ArrangeMode::Full,
            BoardMode::Hex => ArrangeMode::Hex,
        }
    }
}

impl From<ArrangeMode> for BoardMode {
    fn from(m: ArrangeMode) -> BoardMode {
        match m {
            ArrangeMode::Bridge => BoardMode::Bridge,
            ArrangeMode::Split => BoardMode::Split,
            ArrangeMode::OneHand => BoardMode::OneHand,
            ArrangeMode::Full => BoardMode::Full,
            ArrangeMode::Hex => BoardMode::Hex,
        }
    }
}

/// A spot of free glass round the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum SpotKind {
    Above,
    Below,
    Left,
    Right,
    Between,
}

/// What a spot holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum TileKind {
    Empty,
    Trackpad,
    TouchBar,
    Gestures,
    /// A laptop's top row: brightness, the app launcher, music, volume.
    Media,
    /// The computer's own shortcuts: screenshots, screen recording, emoji, lock, force quit.
    System,
}

impl From<Tile> for TileKind {
    fn from(t: Tile) -> TileKind {
        match t {
            Tile::Empty => TileKind::Empty,
            Tile::Trackpad => TileKind::Trackpad,
            Tile::TouchBar => TileKind::TouchBar,
            Tile::Gestures => TileKind::Gestures,
            Tile::Media => TileKind::Media,
            Tile::System => TileKind::System,
        }
    }
}

impl From<TileKind> for Tile {
    fn from(t: TileKind) -> Tile {
        match t {
            TileKind::Empty => Tile::Empty,
            TileKind::Trackpad => Tile::Trackpad,
            TileKind::TouchBar => Tile::TouchBar,
            TileKind::Gestures => Tile::Gestures,
            TileKind::Media => Tile::Media,
            TileKind::System => Tile::System,
        }
    }
}

impl From<Spot> for SpotKind {
    fn from(s: Spot) -> SpotKind {
        match s {
            Spot::Above => SpotKind::Above,
            Spot::Below => SpotKind::Below,
            Spot::Left => SpotKind::Left,
            Spot::Right => SpotKind::Right,
            Spot::Between => SpotKind::Between,
        }
    }
}

/// One tile in the free glass, to draw (and, while arranging, to pick another for).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TileView {
    pub spot: SpotKind,
    pub tile: TileKind,
    pub frame: Frame,
    pub buttons: Vec<TileButton>,
}

/// A button on a tile: a word, or an SF Symbol to draw instead.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TileButton {
    pub frame: Frame,
    pub label: String,
    pub symbol: Option<String>,
}

/// The widest the handles pull the halves apart, in key widths.
const MAX_GAP: f64 = 6.0;

impl Arrangement {
    /// As the board file has it.
    const DESIGNED: Arrangement = Arrangement {
        scale: 1.0,
        dx: 0.0,
        dy: 0.0,
        gap: None,
        trackpad: None,
        width: None,
        fan: None,
        join_space: None,
        stick: None,
        stick_x: None,
        stick_y: None,
        tile_above: None,
        tile_below: None,
        tile_left: None,
        tile_right: None,
        tile_between: None,
        then_above: Vec::new(),
        then_below: Vec::new(),
        then_left: Vec::new(),
        then_right: Vec::new(),
        then_between: Vec::new(),
        mode: None,
        height: None,
        left_hand: None,
        bubbles: Vec::new(),
        curve: None,
        reach: None,
    };
}

impl From<Arranged> for Arrangement {
    fn from(a: Arranged) -> Arrangement {
        Arrangement {
            scale: a.scale,
            dx: a.dx,
            dy: a.dy,
            gap: a.gap,
            trackpad: a.trackpad,
            width: a.width,
            fan: a.fan,
            join_space: a.join_space,
            stick: a.stick,
            stick_x: a.stick_at.map(|p| p.x),
            stick_y: a.stick_at.map(|p| p.y),
            tile_above: a.tiles.above[0].map(TileKind::from),
            then_above: a.tiles.above[1..].iter().flatten().map(|&t| t.into()).collect(),
            tile_below: a.tiles.below[0].map(TileKind::from),
            then_below: a.tiles.below[1..].iter().flatten().map(|&t| t.into()).collect(),
            tile_left: a.tiles.left[0].map(TileKind::from),
            then_left: a.tiles.left[1..].iter().flatten().map(|&t| t.into()).collect(),
            tile_right: a.tiles.right[0].map(TileKind::from),
            then_right: a.tiles.right[1..].iter().flatten().map(|&t| t.into()).collect(),
            tile_between: a.tiles.between[0].map(TileKind::from),
            then_between: a.tiles.between[1..].iter().flatten().map(|&t| t.into()).collect(),
            mode: a.mode.map(BoardMode::from),
            height: a.height,
            left_hand: a.hand.map(|s| s == Side::Left),
            bubbles: a
                .bubbles
                .iter()
                .flatten()
                .map(|b| BubbleSpec {
                    fingers: b.kind == BubbleKind::Fingers,
                    mods: match b.kind {
                        BubbleKind::Mods(m) => m.bits(),
                        BubbleKind::Fingers => 0,
                    },
                    x: b.at.x,
                    y: b.at.y,
                })
                .collect(),
            curve: a.curve,
            reach: a.reach,
        }
    }
}

impl From<Arrangement> for Arranged {
    fn from(a: Arrangement) -> Arranged {
        Arranged {
            scale: a.scale,
            dx: a.dx,
            dy: a.dy,
            gap: a.gap,
            trackpad: a.trackpad,
            width: a.width,
            fan: a.fan,
            join_space: a.join_space,
            stick: a.stick,
            stick_at: a.stick_x.zip(a.stick_y).map(|(x, y)| Point::new(x, y)),
            mode: a.mode.map(ArrangeMode::from),
            height: a.height,
            hand: a.left_hand.map(|left| if left { Side::Left } else { Side::Right }),
            bubbles: std::array::from_fn(|i| {
                a.bubbles.get(i).map(|b| Bubble { kind: b.kind(), at: Point::new(b.x, b.y) })
            }),
            curve: a.curve,
            reach: a.reach,
            tiles: Tiles {
                above: stack(a.tile_above, &a.then_above),
                below: stack(a.tile_below, &a.then_below),
                left: stack(a.tile_left, &a.then_left),
                right: stack(a.tile_right, &a.then_right),
                between: stack(a.tile_between, &a.then_between),
            },
        }
    }
}

/// The rows of buttons the menu can turn on and off (Touch Bar, media keys, gesture keys).
#[uniffi::export]
pub fn button_rows() -> Vec<TileKind> {
    Tile::ROWS.iter().map(|&t| t.into()).collect()
}

/// Whether the row `row` is anywhere in `arrangement`.
#[uniffi::export]
pub fn has_row(arrangement: Arrangement, row: TileKind) -> bool {
    Arranged::from(arrangement).tiles.has(row.into())
}

/// `arrangement` with the row `row` turned on (above the keys) or off (from everywhere).
#[uniffi::export]
pub fn with_row(arrangement: Arrangement, row: TileKind, on: bool) -> Arrangement {
    let a = Arranged::from(arrangement);
    Arranged { tiles: a.tiles.with_row(row.into(), on), ..a }.into()
}

/// A spot's pieces from its first and the ones after it.
fn stack(first: Option<TileKind>, then: &[TileKind]) -> myboard_core::tiles::Stack {
    let mut stack = [None; myboard_core::tiles::STACK];
    stack[0] = first.map(Tile::from);
    for (slot, &t) in stack[1..].iter_mut().zip(then) {
        *slot = Some(t.into());
    }
    stack
}

/// A colour, each channel 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Rgba {
    pub red: f64,
    pub green: f64,
    pub blue: f64,
    pub alpha: f64,
}

impl From<Color> for Rgba {
    fn from(c: Color) -> Rgba {
        let f = |v: u8| f64::from(v) / 255.0;
        Rgba { red: f(c.r), green: f(c.g), blue: f(c.b), alpha: f(c.a) }
    }
}

/// The theme, ready to draw with (`style/themes/default.toml`). Sizes are fractions of the
/// key pitch, as in the theme file.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Look {
    pub background: Rgba,
    pub base: Rgba,
    pub cap: Rgba,
    pub cap_pressed: Rgba,
    pub legend: Rgba,
    pub bar: Rgba,
    pub accent: Rgba,
    pub ok: Rgba,
    pub waiting: Rgba,
    pub paused: Rgba,
    /// Space between caps.
    pub gap: f64,
    pub corner: f64,
    pub legend_size: f64,
    pub label_size: f64,
    pub preview_size: f64,
    pub dimmed_layer: f64,
}

/// One key cap to draw.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Cap {
    /// The cap itself (the touch cell minus the gap).
    pub frame: Frame,
    pub legend: String,
    /// A word ("return") rather than one character: draw it at the smaller label size.
    pub is_word: bool,
    pub pressed: bool,
    /// Part of a handle pair being held or dragged (G+H, 1+0): draw a soft accent.
    pub accent: bool,
    /// Shift, Sym and Num carry a small lamp: lit when caps lock or the layer is on.
    pub lamp: Option<bool>,
    /// Turned this far about its middle, radians, clockwise: 0 unless the board is in the
    /// thumb-arc shape.
    pub angle: f64,
    /// A hold key (core/src/holds.rs): draw a small corner in this colour, so it's easy to
    /// remember which keys do something held. `None` on other keys and on symbol layers.
    pub hold: Option<HoldColour>,
}

/// A hold key's corner colour (core/src/holds.rs `HoldColour`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum HoldColour {
    /// The resize handles, G+H and 1+0.
    Handle,
    /// The computer's own feature (Sym: emoji).
    System,
    /// One you set.
    Yours,
}

impl From<holds::HoldColour> for HoldColour {
    fn from(c: holds::HoldColour) -> HoldColour {
        match c {
            holds::HoldColour::Handle => HoldColour::Handle,
            holds::HoldColour::System => HoldColour::System,
            holds::HoldColour::Yours => HoldColour::Yours,
        }
    }
}

/// One line of the hold keys' legend: the key's name on its cap, what holding it does, and
/// its colour.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct HoldLine {
    pub key: String,
    pub does: String,
    pub colour: HoldColour,
}

/// Every hold key, for the legend (the "i" in the control centre): like a glossary.
#[uniffi::export]
pub fn hold_legend() -> Vec<HoldLine> {
    holds::Holds::builtin()
        .legend()
        .iter()
        .map(|h| HoldLine { key: h.key.name().to_string(), does: h.label.to_string(), colour: h.colour.into() })
        .collect()
}

/// Everything to draw.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Picture {
    pub caps: Vec<Cap>,
    /// One key unit, points: theme sizes are fractions of this.
    pub pitch: f64,
    /// The box round every key (draw the board base under it).
    pub board: Frame,
    /// The strip kept for the top bar.
    pub bar: Frame,
    pub trackpad: Vec<Frame>,
    pub hinge: Option<Frame>,
    /// Two keys are being used as handles (G+H or 1+0): outline the board.
    pub handles: bool,
    /// Key widths between the halves; `None` for a board in one block (nothing to split).
    pub gap: Option<f64>,
    /// The surface is a trackpad right now: dim the keys.
    pub trackpad_mode: bool,
    /// The pointing stick: draw a red ring just filling this square (round the camera).
    pub stick: Option<Frame>,
    /// The bubbles floating over the glass.
    pub bubbles: Vec<BubbleView>,
    /// Glass the app's own controls keep clear of: the island and the status iOS draws by
    /// the closed Duo's camera. `None` elsewhere.
    pub keep_clear: Option<Frame>,
    /// Hexagon keys (the Hex style): draw each cap as a hexagon round its frame, its top and
    /// bottom points reaching a sixth of the frame's height above and below it. A wide key
    /// (the space bar) is a stretched hexagon, flat along the top and bottom.
    pub hex: bool,
    /// The glass the keys may be arranged on (the screen below the top bar).
    pub area: Frame,
    /// The app's menu button, a circle round the camera (on the closed Duo); `None`: the menu
    /// is in the top bar.
    pub menu_button: Option<Frame>,
    /// The island (closed Duo): a capsule round the camera showing the connection. While
    /// it's there the app draws it instead of `menu_button`.
    pub island: Option<Frame>,
    /// What fills the free glass round the keys: trackpads, the Touch Bar, gesture buttons.
    pub tiles: Vec<TileView>,
}

/// The back trackpad right now: fingers counting (not resting or gripping), and whether a
/// tap-and-drag is holding the button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct RearStatus {
    pub fingers: u32,
    pub dragging: bool,
}

/// What to do after a touch or tick.
#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct Reaction {
    /// Send these, in order, through `Link.send`.
    pub send: Vec<Event>,
    /// Play a light haptic tick.
    pub haptic: bool,
    /// The picture changed: call `picture()` and redraw.
    pub redraw: bool,
    /// The handles changed the arrangement: save `arrangement(posture())`.
    pub arranged: bool,
}

/// The few things the picture depends on. Comparing them before and after a touch says
/// whether to redraw: a finger moving the pointer changes nothing here, so it redraws nothing
/// (redrawing on every move made the pointer lag in the prototype).
#[derive(Debug, Clone, PartialEq)]
struct Shown {
    mode: Mode,
    pressed: BTreeSet<KeyId>,
    mods: Modifiers,
    caps_lock: bool,
    sym: bool,
    num: bool,
    /// The Fingers bubble's count, and the modifiers locked on by a bubble.
    bubble_fingers: u8,
    latched: Modifiers,
}

impl Shown {
    fn of(s: &InputState) -> Shown {
        Shown {
            mode: s.mode(),
            pressed: s.pressed(),
            mods: s.modifiers(),
            caps_lock: s.caps_lock,
            sym: s.sym,
            num: s.num,
            bubble_fingers: s.bubble_fingers,
            latched: s.latched,
        }
    }
}

/// Everything the keyboard remembers between calls.
struct State {
    library: Library,
    theme: Theme,
    gestures: Gestures,
    posture: Posture,
    screen: Option<ScreenInfo>,
    layout: Option<Layout>,
    input: InputState,
    /// The open Duo's back screen, once the app has one to offer.
    rear: Option<RearState>,
    thumbs: Thumbs,
    /// The person's arrangement for each posture; missing means as the board file has it.
    arranged: HashMap<Posture, Arrangement>,
    /// Two keys turned into handles (`handles.rs`), while their fingers are down.
    grab: Option<Grabbed>,
    /// The styles "Next style" (hold Q) goes round, in order.
    quick_styles: Vec<BoardMode>,
    /// Swipe typing on every style, not only Hex (where it's always on).
    glide_always: bool,
    /// The words swipe typing knows (built in; never changed or sent anywhere).
    words: Words,
}

/// The styles "Next style" goes round until the person picks their own: the one-handed
/// sweep, the honeycomb, and the plain board.
const QUICK_STYLES: [BoardMode; 3] = [BoardMode::OneHand, BoardMode::Hex, BoardMode::Bridge];

/// The handles being dragged: where they began, the two touches and where they are now.
#[derive(Debug, Clone, Copy)]
struct Grabbed {
    grab: Grab,
    ids: (u32, u32),
    now: (Point, Point),
}

impl State {
    fn board(&self) -> &Board {
        self.library
            .for_posture(self.posture.into())
            .or_else(|| self.library.boards().next())
            .expect("the built-in library has boards")
    }

    /// Lays the board out again (new screen or posture).
    /// The screen below the top bar: where the keys may be arranged.
    fn area(&self) -> Rect {
        let bar = self.bar_frame(self.board()).height;
        self.screen.as_ref().map_or(Rect::default(), |s| Rect::new(0.0, bar, s.width, s.height - bar))
    }

    fn relayout(&mut self) {
        self.layout = self.screen.as_ref().map(|s| {
            let screen = layout::Screen {
                size: Size::new(s.width, s.height),
                points_per_mm: s.points_per_mm,
                hinge: s.hinge.map(Rect::from),
            };
            let cutouts: Vec<Rect> = s.cutouts.iter().copied().map(Rect::from).collect();
            let laid = layout::layout(self.board(), &screen, &cutouts);
            // Arranged within the screen below the top bar (as the board has it, if never
            // arranged): that also fills the free glass with tiles.
            let a = self.arranged.get(&self.posture).cloned().unwrap_or(Arrangement::DESIGNED);
            let (area, pad) = (self.area(), !self.board().trackpad.place.is_empty());
            // A mistake in arranging must never stop the app (it's always tested not to):
            // if it ever does, show the board as the file has it instead.
            std::panic::catch_unwind(|| arrange::arrange(&laid, area, pad, &a.into())).unwrap_or(laid.clone())
        });
        // Swipe typing: always on the honeycomb, and on every style if chosen.
        self.input.tuning.glide = self.glide_always || self.layout.as_ref().is_some_and(|l| l.hex);
    }

    /// Runs the front reducer on one event and collects what it says.
    fn front(&mut self, event: input::Event) -> Reaction {
        let before = Shown::of(&self.input);
        let (next, outputs) = input::reduce(&self.input, &event, &self.board().layers);
        self.input = next;
        let mut next_style = false;
        let mut glided = None;
        let mut reaction = outputs.into_iter().fold(Reaction::default(), |mut r, o| {
            match o {
                Output::Send(m) => r.send.extend(Event::from_message(&m)),
                Output::Haptic => r.haptic = true,
                Output::NextStyle => next_style = true,
                Output::Glide(path) => glided = Some(path),
            }
            r
        });
        if let Some(path) = glided {
            reaction.send.extend(self.type_glide(&path));
        }
        if next_style && self.next_style() {
            reaction.arranged = true;
            reaction.redraw = true;
        }
        reaction.redraw = Shown::of(&self.input) != before;
        // Thumbs resting off the keys pick the spread slot on the back: tell the rear trackpad.
        let middle = self.middle_x();
        let thumbs = self.input.thumbs_off_keys(middle);
        if thumbs != self.thumbs {
            self.thumbs = thumbs;
            let more = self.back(RearEvent::Thumbs(thumbs));
            reaction.send.extend(more.send);
        }
        reaction
    }

    /// The word a slide across the letters spells (`glide.rs`), as key presses, and a space
    /// after it; nothing if it spells no word. Shift tapped first, or caps lock, capitalises
    /// it as it would a typed word.
    fn type_glide(&mut self, path: &[Point]) -> Vec<Event> {
        let Some(l) = &self.layout else { return Vec::new() };
        let letters: Vec<(char, Point)> = l
            .keys
            .iter()
            .filter_map(|k| k.key.letter().map(|c| (c, Point::new(k.rect.mid_x(), k.rect.mid_y()))))
            .collect();
        let Some(word) = glide::decode(path, &letters, l.pitch, &self.words, 1).into_iter().next() else {
            return Vec::new();
        };
        let held = self.input.modifiers();
        let first = if self.input.shift_once { held | Modifiers::SHIFT } else { held };
        self.input.shift_once = false;
        word.chars()
            .enumerate()
            .filter_map(|(i, c)| KeyId::from_name(&c.to_string()).map(|k| (k, if i == 0 { first } else { held })))
            .chain([(KeyId::Space, Modifiers::NONE)])
            .filter_map(|(k, mods)| k.usage().map(|usage| (usage, mods.bits())))
            .flat_map(|(usage, mods)| [true, false].map(|down| Event::Key { usage, mods, down }))
            .collect()
    }

    /// Switches this posture's board to the next quick style after the one it's in (the
    /// first, if it's in none of them), keeping the rest of its arrangement. False if there
    /// are no quick styles.
    fn next_style(&mut self) -> bool {
        let styles = &self.quick_styles;
        let Some(&first) = styles.first() else { return false };
        let mut a = self.arranged.get(&self.posture).cloned().unwrap_or(Arrangement::DESIGNED);
        let at = a.mode.and_then(|m| styles.iter().position(|&s| s == m));
        a.mode = Some(at.map_or(first, |i| styles[(i + 1) % styles.len()]));
        // Each style starts where it sits by itself, not where the last one was dragged.
        (a.dx, a.dy) = (0.0, 0.0);
        self.arranged.insert(self.posture, a);
        self.relayout();
        true
    }

    /// Runs the rear reducer on one event. A spread becomes a layer switch or a hotkey.
    fn back(&mut self, event: RearEvent) -> Reaction {
        let Some(rear) = &self.rear else { return Reaction::default() };
        let (next, outputs) = rearpad::reduce(rear, &event);
        self.rear = Some(next);
        outputs.into_iter().fold(Reaction::default(), |mut r, o| {
            match o {
                RearOutput::Send(m) => r.send.extend(Event::from_message(&m)),
                RearOutput::Spread(spread) => {
                    if let Some(action) = self.gestures.action(spread) {
                        let (layer_event, hotkey) = gestures::perform(action);
                        if let Some(e) = layer_event {
                            let front = self.front(e);
                            r.redraw |= front.redraw;
                            r.send.extend(front.send);
                        }
                        r.send.extend(hotkey.iter().filter_map(Event::from_message));
                        r.haptic = true;
                    }
                }
            }
            r
        })
    }

    fn middle_x(&self) -> f64 {
        let hinge = self.layout.as_ref().and_then(|l| l.hinge);
        hinge.map(|h| h.mid_x()).or_else(|| self.screen.as_ref().map(|s| s.width / 2.0)).unwrap_or(0.0)
    }

    fn picture(&self) -> Picture {
        let empty = Frame { x: 0.0, y: 0.0, width: 0.0, height: 0.0 };
        let Some(l) = &self.layout else {
            return Picture {
                caps: vec![],
                pitch: 0.0,
                board: empty,
                bar: empty,
                trackpad: vec![],
                hinge: None,
                handles: false,
                gap: None,
                trackpad_mode: false,
                stick: None,
                bubbles: vec![],
                keep_clear: None,
                hex: false,
                area: empty,
                menu_button: None,
                island: None,
                tiles: vec![],
            };
        };
        let board = self.board();
        let shifted = self.input.modifiers().contains(Modifiers::SHIFT);
        let pressed = self.input.pressed();
        let accented = handles::accented(&pressed, self.grab.map(|g| g.grab.handle));
        let caps = l
            .keys
            .iter()
            .map(|k| {
                let legend = face::legend(k.key, self.input.layer(), shifted, &board.layers);
                let lamp = match k.key {
                    KeyId::Shift => Some(self.input.caps_lock || self.input.shift_once),
                    KeyId::Sym => Some(self.input.sym),
                    KeyId::Num => Some(self.input.num),
                    _ => None,
                };
                Cap {
                    frame: k.cap(self.theme.keys.gap * l.pitch).into(),
                    is_word: legend.chars().count() > 1,
                    legend,
                    pressed: pressed.contains(&k.key),
                    accent: accented.contains(&k.key),
                    lamp,
                    angle: k.angle,
                    // Only on the base layer, where holding does it.
                    hold: self
                        .input
                        .holds
                        .get(k.key)
                        .filter(|_| !self.input.sym && !self.input.num)
                        .map(|h| h.colour.into()),
                }
            })
            .collect();
        Picture {
            caps,
            pitch: l.pitch,
            board: l.board.into(),
            bar: self.bar_frame(board),
            trackpad: l.trackpad.iter().copied().map(Frame::from).collect(),
            area: self.area().into(),
            menu_button: l.menu.map(Frame::from),
            island: l.island.map(Frame::from),
            tiles: l
                .tiles
                .iter()
                .map(|t| TileView {
                    spot: t.spot.into(),
                    tile: t.tile.into(),
                    frame: t.rect.into(),
                    buttons: t
                        .buttons
                        .iter()
                        .map(|b| TileButton {
                            frame: b.rect.into(),
                            label: b.label.to_string(),
                            symbol: b.symbol.map(str::to_string),
                        })
                        .collect(),
                })
                .collect(),
            stick: l.stick.map(|s| {
                let r = s.ring;
                Frame { x: s.centre.x - r, y: s.centre.y - r, width: 2.0 * r, height: 2.0 * r }
            }),
            bubbles: l
                .bubbles
                .iter()
                .map(|b| {
                    let r = b.radius;
                    let frame = Frame { x: b.centre.x - r, y: b.centre.y - r, width: 2.0 * r, height: 2.0 * r };
                    match b.kind {
                        BubbleKind::Fingers => BubbleView {
                            frame,
                            fingers: true,
                            // At 1 it drags rather than counting as one finger.
                            label: match self.input.bubble_fingers {
                                1 => "drag".to_string(),
                                n => n.to_string(),
                            },
                            lit: false,
                        },
                        BubbleKind::Mods(m) => BubbleView {
                            frame,
                            fingers: false,
                            label: mods_word(m),
                            lit: self.input.latched.contains(m),
                        },
                    }
                })
                .collect(),
            keep_clear: l.keep_clear.map(Frame::from),
            hex: l.hex,
            hinge: l.hinge.map(Frame::from),
            handles: self.grab.is_some(),
            gap: arrange::halves_gap(l),
            trackpad_mode: self.input.mode() == Mode::Trackpad,
        }
    }

    /// Two handle keys held still long enough: let them go (the key-ups go out) and start
    /// dragging. Only while typing, and one grab at a time.
    fn take_handles(&mut self, time: f64) -> Reaction {
        if self.grab.is_some() || self.input.mode() != Mode::Keyboard {
            return Reaction::default();
        }
        let Some(l) = &self.layout else { return Reaction::default() };
        let held = self.input.held_keys();
        let Some((handle, left, right)) = handles::pair_held(&held, time) else { return Reaction::default() };
        let at = |id| held.iter().find(|h| h.id == id).map_or(Point::default(), |h| h.last);
        let from = self.arranged.get(&self.posture).cloned().unwrap_or(Arrangement::DESIGNED);
        let grab = Grab {
            handle,
            left: at(left),
            right: at(right),
            from: Arrangement { gap: from.gap.or(arrange::halves_gap(l)), ..from }.into(),
            pitch: l.pitch,
            board_width: l.board.width,
            board_height: l.board.height,
            widen: l.hinge.is_some_and(|h| h.height > h.width),
        };
        let mut r = [left, right].into_iter().fold(Reaction::default(), |mut r, id| {
            let cancel = input::Event::Touch { id, phase: Phase::Cancelled, at: at(id), time, zone: Zone::Chrome };
            r.send.extend(self.front(cancel).send);
            r
        });
        self.grab = Some(Grabbed { grab, ids: (left, right), now: (at(left), at(right)) });
        r.haptic = true;
        r.redraw = true;
        r
    }

    /// A touch on a handle: rearrange as it moves; lifting either finger ends the drag.
    /// `None` when the touch isn't a handle.
    fn handle_touch(&mut self, id: u32, phase: TouchPhase, at: Point) -> Option<Reaction> {
        let mut g = self.grab?;
        if id != g.ids.0 && id != g.ids.1 {
            return None;
        }
        if matches!(phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.grab = None;
            return Some(Reaction { redraw: true, ..Reaction::default() });
        }
        if id == g.ids.0 {
            g.now.0 = at
        } else {
            g.now.1 = at
        }
        self.grab = Some(g);
        let a = handles::drag(&g.grab, g.now.0, g.now.1);
        let a = Arrangement {
            scale: a.scale.clamp(arrange::MIN_SCALE, 1.0),
            gap: a.gap.map(|gap| gap.min(MAX_GAP)),
            // The core stops it at the glass's edges (`arrange`); here only the narrowest.
            width: a.width.map(|w| w.max(arrange::MIN_SCALE)),
            height: a.height.map(|h| h.max(arrange::MIN_SCALE)),
            // Tuned by hand now: the mode's own choices no longer apply.
            mode: None,
            ..Arrangement::from(a)
        };
        self.arranged.insert(self.posture, a);
        self.relayout();
        Some(Reaction { redraw: true, arranged: true, ..Reaction::default() })
    }

    /// The top bar: the board's `bar` strip along the top edge. None on a board with the menu
    /// round the camera (the closed Duo): the island holds the controls there.
    fn bar_frame(&self, board: &Board) -> Frame {
        let width = self.screen.as_ref().map_or(0.0, |s| s.width);
        if board.camera_button {
            return Frame { x: 0.0, y: 0.0, width, height: 0.0 };
        }
        let height = board
            .reserves
            .iter()
            .find_map(|r| match r.area {
                ReserveArea::Edge { size, .. } if r.name == "bar" => Some(size),
                _ => None,
            })
            .unwrap_or(self.theme.bar.height_pt);
        Frame { x: 0.0, y: 0.0, width, height }
    }
}

/// The board on screen. One per keyboard screen.
#[derive(uniffi::Object)]
pub struct Keyboard {
    state: Mutex<State>,
}

#[uniffi::export]
impl Keyboard {
    /// A keyboard with the built-in boards, theme and gestures.
    #[uniffi::constructor]
    pub fn new(posture: Posture) -> Arc<Keyboard> {
        let theme = Theme::parse(myboard_core::builtin::THEME).expect("the built-in theme is valid");
        let tuning = Tuning::from_feel(&theme.feel);
        let state = State {
            library: Library::builtin(),
            gestures: Gestures::builtin(),
            theme,
            posture,
            screen: None,
            layout: None,
            input: InputState::new(tuning),
            rear: None,
            thumbs: Thumbs::default(),
            arranged: HashMap::new(),
            grab: None,
            quick_styles: QUICK_STYLES.to_vec(),
            glide_always: false,
            words: glide::english(),
        };
        Arc::new(Keyboard { state: Mutex::new(state) })
    }

    /// The colours and sizes to draw with.
    pub fn look(&self) -> Look {
        let s = self.state.lock().unwrap();
        let c = |token: &str| s.theme.color(token).map(Rgba::from).expect("required colours are checked on load");
        let k = &s.theme.keys;
        Look {
            background: c("background"),
            base: c("base"),
            cap: c("cap"),
            cap_pressed: c("cap_pressed"),
            legend: c("legend"),
            bar: c("bar"),
            accent: c("accent"),
            ok: c("ok"),
            waiting: c("waiting"),
            paused: c("paused"),
            gap: k.gap,
            corner: k.corner,
            legend_size: k.legend_size,
            label_size: k.label_size,
            preview_size: k.preview_size,
            dimmed_layer: k.dimmed_layer,
        }
    }

    /// The screen changed (size, rotation, hinge): lay the board out again.
    pub fn set_screen(&self, screen: ScreenInfo) {
        let mut s = self.state.lock().unwrap();
        s.screen = Some(screen);
        s.relayout();
    }

    /// Shift as a toggle (a tap shifts the next key) or held (the default).
    pub fn set_shift_toggles(&self, on: bool) {
        self.state.lock().unwrap().input.tuning.shift_toggles = on;
    }

    /// The device is held differently: switch boards.
    pub fn set_posture(&self, posture: Posture) {
        let mut s = self.state.lock().unwrap();
        s.posture = posture;
        s.relayout();
    }

    /// The person moved, resized, split or joined the board for `posture`. `None` puts it back
    /// as the board file has it.
    pub fn set_arrangement(&self, posture: Posture, arrangement: Option<Arrangement>) {
        let mut s = self.state.lock().unwrap();
        match arrangement {
            Some(a) => s.arranged.insert(posture, a),
            None => s.arranged.remove(&posture),
        };
        s.relayout();
    }

    /// The styles "Next style" (hold Q) goes round, in order. Empty turns it off.
    pub fn set_quick_styles(&self, styles: Vec<BoardMode>) {
        self.state.lock().unwrap().quick_styles = styles;
    }

    /// Swipe typing on every style (it's always on in Hex).
    pub fn set_swipe_typing(&self, on: bool) {
        let mut s = self.state.lock().unwrap();
        s.glide_always = on;
        s.relayout();
    }

    /// The styles "Next style" goes round now.
    pub fn quick_styles(&self) -> Vec<BoardMode> {
        self.state.lock().unwrap().quick_styles.clone()
    }

    /// How the board for `posture` is arranged now (`None`: as the board file has it). Read
    /// it to save after a reaction says `arranged`.
    pub fn arrangement(&self, posture: Posture) -> Option<Arrangement> {
        self.state.lock().unwrap().arranged.get(&posture).cloned()
    }

    pub fn posture(&self) -> Posture {
        self.state.lock().unwrap().posture
    }

    /// Everything to draw, as it is now.
    pub fn picture(&self) -> Picture {
        self.state.lock().unwrap().picture()
    }

    /// A touch on the front screen, in points; `time` in seconds (the touch's timestamp).
    pub fn touch(&self, id: u32, phase: TouchPhase, x: f64, y: f64, time: f64) -> Reaction {
        let mut s = self.state.lock().unwrap();
        let at = Point::new(x, y);
        if let Some(r) = s.handle_touch(id, phase, at) {
            return r;
        }
        let Some(zone) = s.layout.as_ref().map(|l| l.zone_at(at)) else { return Reaction::default() };
        s.front(input::Event::Touch { id, phase: phase.into(), at, time, zone })
    }

    /// Once a frame: key repeat, the trackpad's idle revert, resting fingers on the back.
    pub fn tick(&self, time: f64) -> Reaction {
        let mut s = self.state.lock().unwrap();
        let grabbed = s.take_handles(time);
        let front = s.front(input::Event::Tick(time));
        let back = s.back(RearEvent::Tick(time));
        Reaction {
            send: [grabbed.send, front.send, back.send].concat(),
            haptic: grabbed.haptic || front.haptic || back.haptic,
            redraw: grabbed.redraw || front.redraw || back.redraw,
            // (A hold key set to Next style switches the board on a tick.)
            arranged: grabbed.arranged || front.arranged,
        }
    }

    /// The Keyboard / Trackpad buttons.
    pub fn choose_trackpad(&self, on: bool) -> Reaction {
        let mode = if on { Mode::Trackpad } else { Mode::Keyboard };
        self.state.lock().unwrap().front(input::Event::ChooseMode(mode))
    }

    /// A surface to use as the back trackpad (size in its own points). `mirrored`: true for
    /// the real back screen (seen from behind, left and right swap); false for a practice pad
    /// on the front screen.
    pub fn set_rear_screen(&self, width: f64, height: f64, points_per_mm: f64, mirrored: bool) {
        let mut s = self.state.lock().unwrap();
        // Keep a 4 mm grip margin round the edge, where fingers hold the device.
        let grip = 4.0 * points_per_mm;
        let config =
            RearConfig { mirror_x: mirrored, ..RearConfig::for_screen(Size::new(width, height), grip, s.input.tuning) };
        s.rear = Some(RearState::new(config));
    }

    /// Stop using a back trackpad.
    pub fn clear_rear_screen(&self) {
        self.state.lock().unwrap().rear = None;
    }

    /// What the back trackpad is doing, for an on-screen hint.
    pub fn rear_status(&self) -> RearStatus {
        let s = self.state.lock().unwrap();
        s.rear.as_ref().map_or(RearStatus { fingers: 0, dragging: false }, |r| RearStatus {
            fingers: r.active_fingers() as u32,
            dragging: r.dragging(),
        })
    }

    /// A touch on the back screen, in its own points.
    pub fn rear_touch(&self, id: u32, phase: TouchPhase, x: f64, y: f64, time: f64) -> Reaction {
        let event = RearEvent::Touch { id, phase: phase.into(), at: Point::new(x, y), time };
        self.state.lock().unwrap().back(event)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_turns_rows_on_and_off() {
        let a = Arrangement { tile_below: Some(TileKind::Gestures), ..Arrangement::DESIGNED };
        let on = with_row(a.clone(), TileKind::Media, true);
        assert_eq!(on.tile_above, Some(TileKind::Media));
        assert!(has_row(on.clone(), TileKind::Media) && has_row(on.clone(), TileKind::Gestures));
        let off = with_row(on, TileKind::Gestures, false);
        assert_eq!(off.tile_below, None);
        assert!(!has_row(off, TileKind::Gestures));
        assert_eq!(button_rows(), [TileKind::TouchBar, TileKind::Media, TileKind::System, TileKind::Gestures]);
    }

    fn phone() -> Arc<Keyboard> {
        let k = Keyboard::new(Posture::Slab);
        k.set_screen(ScreenInfo { width: 852.0, height: 393.0, points_per_mm: 6.0, hinge: None, cutouts: vec![] });
        k
    }

    fn centre(f: &Frame) -> (f64, f64) {
        (f.x + f.width / 2.0, f.y + f.height / 2.0)
    }

    #[test]
    fn tapping_a_key_sends_down_then_up_and_redraws_it_pressed() {
        let k = phone();
        let pic = k.picture();
        let a = pic.caps.iter().find(|c| c.legend == "a").expect("the slab board has a");
        let (x, y) = centre(&a.frame);
        let down = k.touch(1, TouchPhase::Began, x, y, 0.0);
        assert_eq!(down.send, vec![Event::Key { usage: 0x04, mods: 0, down: true }]);
        assert!(down.redraw && down.haptic);
        assert!(k.picture().caps.iter().any(|c| c.legend == "a" && c.pressed));
        let up = k.touch(1, TouchPhase::Ended, x, y, 0.05);
        assert_eq!(up.send, vec![Event::Key { usage: 0x04, mods: 0, down: false }]);
    }

    #[test]
    fn the_picture_has_a_bar_on_top_and_keys_below_it() {
        let pic = phone().picture();
        assert_eq!(pic.bar.height, 54.0);
        assert!(!pic.caps.is_empty() && pic.caps.iter().all(|c| c.frame.y >= pic.bar.height));
        assert!(pic.caps.iter().any(|c| c.lamp.is_some()), "shift has a lamp");
    }

    #[test]
    fn hold_keys_carry_a_coloured_corner_and_are_all_in_the_legend() {
        let pic = phone().picture();
        let corner = |legend: &str| pic.caps.iter().find(|c| c.legend == legend).and_then(|c| c.hold);
        assert_eq!(corner("w"), Some(HoldColour::Yours));
        assert_eq!(corner("g"), Some(HoldColour::Handle));
        assert_eq!(corner("a"), None);
        let legend = hold_legend();
        assert!(legend.iter().any(|l| l.key == "sym" && l.does == "Emoji" && l.colour == HoldColour::System));
    }

    #[test]
    fn bubbles_are_saved_with_the_arrangement_and_drawn_where_they_were_put() {
        let k = phone();
        let ctrl_alt = new_bubble(false, 1 | 4, 0);
        let fingers = new_bubble(true, 0, 1);
        let a = Arrangement { bubbles: vec![ctrl_alt, fingers], ..Arrangement::DESIGNED };
        k.set_arrangement(Posture::Slab, Some(a));
        assert_eq!(k.arrangement(Posture::Slab).map(|a| a.bubbles), Some(vec![ctrl_alt, fingers]));
        let pic = k.picture();
        let words: Vec<&str> = pic.bubbles.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(words, ["⌃⌥", "3"]);
        let area = pic.area;
        let mid = |f: &Frame| (f.x + f.width / 2.0, f.y + f.height / 2.0);
        let (x, _) = mid(&pic.bubbles[0].frame);
        assert!((x - (area.x + ctrl_alt.x * area.width)).abs() < 1.0, "where it was put");
    }

    #[test]
    fn holding_q_goes_round_the_quick_styles_and_says_to_save() {
        let k = phone();
        // Hold Q (wherever the style just put it) past the hold time, and let go.
        let hold_q = |t: f64| {
            let q = k.picture().caps.iter().find(|c| c.legend == "q").map(|c| centre(&c.frame)).unwrap();
            k.touch(1, TouchPhase::Began, q.0, q.1, t);
            let r = k.tick(t + 0.5);
            k.touch(1, TouchPhase::Ended, q.0, q.1, t + 0.6);
            r
        };
        let style = || k.arrangement(Posture::Slab).and_then(|a| a.mode);
        let r = hold_q(0.0);
        assert!(r.arranged && r.redraw && r.send.is_empty(), "saved, and nothing goes to the computer");
        assert_eq!(style(), Some(BoardMode::OneHand));
        hold_q(2.0);
        assert_eq!(style(), Some(BoardMode::Hex));
        assert!(k.picture().hex, "the honeycomb");
        hold_q(4.0);
        assert_eq!(style(), Some(BoardMode::Bridge));
        // Your own list goes round instead; an empty one turns it off.
        k.set_quick_styles(vec![BoardMode::Hex, BoardMode::Split]);
        hold_q(6.0);
        assert_eq!(style(), Some(BoardMode::Hex));
        k.set_quick_styles(vec![]);
        assert!(!hold_q(8.0).arranged);
        assert_eq!(style(), Some(BoardMode::Hex));
    }

    #[test]
    fn sliding_across_the_letters_types_the_word_and_a_space_and_a_tap_still_types_one() {
        let k = phone();
        k.set_arrangement(Posture::Slab, Some(Arrangement { mode: Some(BoardMode::Hex), ..Arrangement::DESIGNED }));
        let at = |legend: &str| {
            k.picture().caps.iter().find(|c| c.legend == legend).map(|c| centre(&c.frame)).expect("a letter")
        };
        // h, e, l, o: down on h, through e and l, up on o.
        let stops: Vec<(f64, f64)> = ["h", "e", "l", "o"].into_iter().map(at).collect();
        k.touch(1, TouchPhase::Began, stops[0].0, stops[0].1, 0.0);
        let mut t = 0.0;
        let mut sent = Vec::new();
        for w in stops.windows(2) {
            for s in 1..=8 {
                let f = s as f64 / 8.0;
                t += 0.01;
                let (x, y) = (w[0].0 + (w[1].0 - w[0].0) * f, w[0].1 + (w[1].1 - w[0].1) * f);
                sent.extend(k.touch(1, TouchPhase::Moved, x, y, t).send);
            }
        }
        let end = stops[3];
        sent.extend(k.touch(1, TouchPhase::Ended, end.0, end.1, t + 0.01).send);
        let typed: Vec<u16> = sent
            .iter()
            .filter_map(|e| match e {
                Event::Key { usage, down: true, .. } => Some(*usage),
                _ => None,
            })
            .collect();
        // h e l l o, then a space.
        assert_eq!(typed, [0x0B, 0x08, 0x0F, 0x0F, 0x12, 0x2C]);
        // A tap types its letter as it lifts.
        let a = at("a");
        assert!(k.touch(2, TouchPhase::Began, a.0, a.1, 5.0).send.is_empty(), "waits, in case it slides");
        let up = k.touch(2, TouchPhase::Ended, a.0, a.1, 5.05).send;
        assert_eq!(
            up,
            [Event::Key { usage: 0x04, mods: 0, down: true }, Event::Key { usage: 0x04, mods: 0, down: false }]
        );
        // Off Hex (and not chosen for every style), a key types the moment it goes down.
        k.set_arrangement(Posture::Slab, None);
        let a = at("a");
        assert!(!k.touch(3, TouchPhase::Began, a.0, a.1, 6.0).send.is_empty());
    }

    #[test]
    fn closed_duo_has_no_top_bar() {
        let k = Keyboard::new(Posture::DuoClosed);
        k.set_screen(ScreenInfo { width: 540.0, height: 720.0, points_per_mm: 6.0, hinge: None, cutouts: vec![] });
        assert_eq!(k.picture().bar.height, 0.0, "the island holds the controls");
    }

    #[test]
    fn a_spread_on_the_back_switches_layer() {
        let k = Keyboard::new(Posture::DuoThumbs);
        k.set_screen(ScreenInfo { width: 860.0, height: 420.0, points_per_mm: 6.0, hinge: None, cutouts: vec![] });
        k.set_rear_screen(400.0, 300.0, 6.0, true);
        // Two fingers each hand near the middle, moving out to the edges.
        let starts = [(1, 160.0), (2, 170.0), (3, 230.0), (4, 240.0)];
        for (id, x) in starts {
            k.rear_touch(id, TouchPhase::Began, x, 150.0, 0.0);
        }
        let moved: Vec<Reaction> = (1..=6)
            .flat_map(|step| {
                let dx = 8.0 * f64::from(step);
                starts.map(|(id, x)| {
                    let to = if x < 200.0 { x - dx } else { x + dx };
                    k.rear_touch(id, TouchPhase::Moved, to, 150.0, 0.02 * f64::from(step))
                })
            })
            .collect();
        assert!(moved.iter().any(|r| r.redraw), "the layer changed, so the keys redraw");
        assert!(k.picture().caps.iter().any(|c| c.legend == "abc"), "a layer is showing");
    }

    #[test]
    fn a_practice_pad_points_the_way_the_finger_goes() {
        let k = phone();
        k.set_rear_screen(400.0, 300.0, 6.0, false);
        k.rear_touch(1, TouchPhase::Began, 200.0, 150.0, 0.0);
        assert_eq!(k.rear_status().fingers, 1);
        let moved: Vec<Event> = (1..=5)
            .flat_map(|i| {
                k.rear_touch(1, TouchPhase::Moved, 200.0 + 5.0 * f64::from(i), 150.0, 0.016 * f64::from(i)).send
            })
            .collect();
        let dx: f32 = moved.iter().map(|e| if let Event::Pointer { dx, .. } = e { *dx } else { 0.0 }).sum();
        assert!(dx > 0.0, "unmirrored: a finger moving right moves the pointer right");
        k.clear_rear_screen();
        assert_eq!(k.rear_status().fingers, 0);
    }

    #[test]
    fn an_arrangement_moves_the_keys_and_none_puts_them_back() {
        let k = phone();
        let before = k.picture();
        assert!(before.gap.unwrap() < 1e-6, "the sideways board is one seamless block");
        let split =
            Arrangement { scale: 0.8, dx: 0.0, dy: 0.0, gap: Some(1.0), trackpad: Some(true), ..Arrangement::DESIGNED };
        k.set_arrangement(Posture::Slab, Some(split.clone()));
        let after = k.picture();
        assert!((after.gap.unwrap() - 1.0).abs() < 1e-6 && after.pitch < before.pitch);
        assert!(!after.trackpad.is_empty(), "free glass round a smaller board is trackpad");
        // The strip above the smaller board as a Touch Bar: buttons drawn, and no trackpad there.
        k.set_arrangement(Posture::Slab, Some(Arrangement { tile_above: Some(TileKind::TouchBar), ..split }));
        let bar = k.picture();
        let above = bar.tiles.iter().find(|t| t.spot == SpotKind::Above).expect("room above");
        assert!(above.tile == TileKind::TouchBar && above.buttons.first().is_some_and(|b| b.label == "esc"));
        assert!(bar.trackpad.len() < after.trackpad.len());
        assert!(after.caps.iter().all(|c| c.frame.y >= after.bar.height), "still below the bar");
        k.set_arrangement(Posture::Slab, None);
        assert_eq!(k.picture(), before);
    }

    #[test]
    fn holding_g_and_h_then_pulling_apart_splits_the_board() {
        let k = phone();
        let at = |legend: &str| centre(&k.picture().caps.iter().find(|c| c.legend == legend).unwrap().frame);
        let ((gx, gy), (hx, hy)) = (at("g"), at("h"));
        k.touch(1, TouchPhase::Began, gx, gy, 0.0);
        k.touch(2, TouchPhase::Began, hx, hy, 0.02);
        assert!(!k.tick(0.2).redraw, "not yet: two keys overlapping in typing aren't handles");
        let grabbed = k.tick(0.5);
        assert!(grabbed.redraw && grabbed.haptic && k.picture().handles);
        assert!(grabbed.send.iter().all(|e| matches!(e, Event::Key { down: false, .. })), "both keys let go");
        let pitch = k.picture().pitch;
        k.touch(1, TouchPhase::Moved, gx - pitch, gy, 0.6);
        let pulled = k.touch(2, TouchPhase::Moved, hx + pitch, hy, 0.6);
        assert!(pulled.arranged && pulled.send.is_empty(), "handles type nothing");
        let gap = k.picture().gap.unwrap();
        assert!(gap > 1.5, "pulled two key widths apart, gap {gap}");
        k.touch(1, TouchPhase::Ended, gx - pitch, gy, 0.7);
        assert!(!k.picture().handles);
        let saved = k.arrangement(Posture::Slab).unwrap().gap.unwrap();
        assert!((saved - gap).abs() < 1e-6, "kept for saving");
    }

    #[test]
    fn the_look_comes_from_the_theme() {
        let look = phone().look();
        assert_eq!(look.base, Rgba { red: 0.0, green: 0.0, blue: 0.0, alpha: 1.0 }, "the wells are black");
        assert!(look.legend_size > look.label_size);
    }
}
