//! Board files: the TOML that says what a keyboard looks like (see `docs/DSL.md`).
//!
//! Reading happens in two steps, both pure:
//!
//! 1. [`Board::parse`] turns one file's text into a [`Board`], checking its shape: every row
//!    adds up to its half's width, every key name is known, tall keys fit, half-keys pair up.
//! 2. [`Library::new`] takes every board file plus the posture index, resolves
//!    `inherits_layers`, and checks each finished board can type every printable ASCII
//!    character.
//!
//! The file's text is first read into "raw" structs that mirror the TOML exactly (serde does
//! that), then each raw struct is checked and turned into the tidy public type.

use crate::keys::KeyId;
use crate::reach;
use serde::Deserialize;
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------------------------

/// Why a board, index or theme file was refused. The message says where and what.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum DslError {
    #[error("not valid TOML: {0}")]
    Toml(String),
    #[error("board `{board}`, {side} half, row {row}: {message}")]
    Row { board: String, side: &'static str, row: usize, message: String },
    #[error("board `{board}`: {message}")]
    Board { board: String, message: String },
    #[error("posture index: {0}")]
    Index(String),
    #[error("theme: {0}")]
    Theme(String),
}

fn board_err(board: &str, message: impl Into<String>) -> DslError {
    DslError::Board { board: board.to_string(), message: message.into() }
}

// ---------------------------------------------------------------------------------------------
// The finished types
// ---------------------------------------------------------------------------------------------

/// How keys grow to fill the space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// Square keys, as big as the width allows (then capped by the height and `unit.max_mm`).
    #[default]
    Width,
    /// As `Width`, then rows stretch taller to use spare height, up to `unit.row_max`.
    Stretch,
}

/// The key unit: how big one key may get, and how tall a row is.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Unit {
    /// Never bigger than this, in millimetres (a laptop key is about 19).
    pub max_mm: f64,
    /// Smaller than this and the layout reports itself `cramped`.
    pub min_mm: f64,
    /// A row's height, in units of the key pitch (1 = square keys).
    pub row: f64,
    /// With `fit = "stretch"`, the tallest a row may grow, in units.
    pub row_max: f64,
}

impl Default for Unit {
    fn default() -> Self {
        Unit { max_mm: 19.0, min_mm: 9.0, row: 1.0, row_max: 1.4 }
    }
}

/// Which half of the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub fn name(self) -> &'static str {
        match self {
            Side::Left => "left",
            Side::Right => "right",
        }
    }
}

/// Where a half sits when the keys don't fill the width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Anchor {
    /// Against its own screen edge (thumbs at the sides).
    Edge,
    /// Against the hinge, or the screen's middle when there is none, `gap` units from the
    /// other half.
    #[default]
    Hinge,
}

/// Which part of its slot a key takes: the whole slot, or half of it (`up/top` and
/// `down/bottom` stack in one slot; `left/l` and `right/r` sit side by side).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Whole,
    Top,
    Bottom,
    Left,
    Right,
}

/// One key placed in its half, in key units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    pub key: KeyId,
    /// Column of its left edge, in units from the half's left edge.
    pub col: f64,
    /// Row index, 0 at the top.
    pub row: usize,
    /// Width in units.
    pub width: f64,
    /// Height in rows (2 for a tall Return).
    pub height: usize,
    pub part: Part,
}

/// One half of the board (a one-block board has a single half).
#[derive(Debug, Clone, PartialEq)]
pub struct Half {
    pub side: Side,
    pub anchor: Anchor,
    /// Width in units; every row adds up to it.
    pub columns: f64,
    /// How many rows.
    pub rows: usize,
    pub slots: Vec<Slot>,
}

/// Which screen edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// Which screen corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Space the keys must leave alone, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReserveArea {
    /// A strip along an edge (the top bar): the board is laid out in what's left.
    Edge { edge: Edge, size: f64 },
    /// A box in a corner (a camera): keys move or shrink to stay clear of it.
    Corner { corner: Corner, width: f64, height: f64 },
}

/// A named reserved area.
#[derive(Debug, Clone, PartialEq)]
pub struct Reserve {
    pub name: String,
    pub area: ReserveArea,
}

/// Where the trackpad goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackpadPlace {
    /// The space above the board.
    Above,
    /// The gap between the two halves.
    Between,
}

/// The trackpad: where, and how much of the height it keeps for itself.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Trackpad {
    pub place: Vec<TrackpadPlace>,
    /// With `above`: the least share (0..1) of the height kept for the trackpad.
    pub share: f64,
}

/// The two layers a board can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerName {
    /// Punctuation through letter keys.
    Sym,
    /// Digits through letter keys (boards with no number row).
    Num,
    /// What a key types with Shift, where that differs from a Mac keyboard: as on a phone,
    /// Shift + period is `?` and Shift + comma is `!` (not `>` and `<`).
    Shift,
}

impl LayerName {
    pub fn from_name(s: &str) -> Option<LayerName> {
        match s {
            "sym" => Some(LayerName::Sym),
            "num" => Some(LayerName::Num),
            "shift" => Some(LayerName::Shift),
            _ => None,
        }
    }
    /// The key that switches this layer on and off.
    pub fn toggle_key(self) -> KeyId {
        match self {
            LayerName::Sym => KeyId::Sym,
            LayerName::Num => KeyId::Num,
            LayerName::Shift => KeyId::Shift,
        }
    }
}

/// What a key types while its layer is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerTarget {
    /// A character (`q = "!"`): the core finds the key, and Shift if needed, that types it.
    Char(char),
    /// Another key by name (`tab = "esc"`), for keys that type no character.
    Key(KeyId),
}

impl LayerTarget {
    /// The key to send, and whether Shift must be added.
    pub fn key_and_shift(self) -> Option<(KeyId, bool)> {
        match self {
            LayerTarget::Char(c) => KeyId::for_char(c),
            LayerTarget::Key(k) => Some((k, false)),
        }
    }
    /// The character it types, if any.
    pub fn char_typed(self) -> Option<char> {
        match self {
            LayerTarget::Char(c) => Some(c),
            LayerTarget::Key(k) => k.facts().plain,
        }
    }
}

/// Every layer of a board: layer -> (key -> what it types).
pub type Layers = BTreeMap<LayerName, BTreeMap<KeyId, LayerTarget>>;

/// A whole board, checked and ready for [`crate::layout::layout`].
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    pub name: String,
    pub fit: Fit,
    pub unit: Unit,
    /// Units between the two halves (0: one block).
    pub gap: f64,
    /// Points kept clear around the board.
    pub margin: f64,
    pub halves: Vec<Half>,
    pub reserves: Vec<Reserve>,
    pub trackpad: Trackpad,
    /// Its layers, after inheritance when it came from a [`Library`].
    pub layers: Layers,
    /// The board whose layers this one starts from.
    pub inherits_layers: Option<String>,
    /// A pointing stick ringed round the camera cutout (see [`crate::layout::Stick`]).
    pub stick: bool,
    /// The app's menu button ringed round the camera cutout, with glass kept clear round it
    /// (see [`crate::layout::Layout::menu`]).
    pub camera_button: bool,
}

impl Board {
    /// Every key on the board, in order (a key can appear twice, like space).
    pub fn keys(&self) -> impl Iterator<Item = KeyId> + '_ {
        self.halves.iter().flat_map(|h| h.slots.iter().map(|s| s.key))
    }

    /// The most rows any half has.
    pub fn rows(&self) -> usize {
        self.halves.iter().map(|h| h.rows).max().unwrap_or(0)
    }

    /// The half on `side`, if there is one.
    pub fn half(&self, side: Side) -> Option<&Half> {
        self.halves.iter().find(|h| h.side == side)
    }

    /// Reads and checks one board file. Inherited layers are *not* resolved here (that needs
    /// the other boards: see [`Library::new`]).
    pub fn parse(src: &str) -> Result<Board, DslError> {
        let raw: RawBoard = toml::from_str(src).map_err(|e| DslError::Toml(e.to_string()))?;
        board_from_raw(raw)
    }
}

// ---------------------------------------------------------------------------------------------
// Raw structs: the TOML exactly as written
// ---------------------------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBoard {
    name: String,
    /// Each half's width, unless the half says otherwise.
    columns: Option<f64>,
    #[serde(default)]
    fit: Fit,
    gap: Option<f64>,
    margin: Option<f64>,
    #[serde(default)]
    unit: Unit,
    inherits_layers: Option<String>,
    #[serde(default)]
    stick: bool,
    #[serde(default)]
    camera_button: bool,
    #[serde(default, rename = "half")]
    halves: Vec<RawHalf>,
    #[serde(default, rename = "reserve")]
    reserves: Vec<RawReserve>,
    #[serde(default)]
    trackpad: Trackpad,
    #[serde(default, rename = "layer")]
    layers: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHalf {
    side: Side,
    #[serde(default)]
    anchor: Anchor,
    columns: Option<f64>,
    rows: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawReserve {
    name: String,
    edge: Option<Edge>,
    corner: Option<Corner>,
    size: RawSize,
}

/// `size = 54` or `size = [40, 30]`.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawSize {
    One(f64),
    Two([f64; 2]),
}

// ---------------------------------------------------------------------------------------------
// Raw -> checked
// ---------------------------------------------------------------------------------------------

fn board_from_raw(raw: RawBoard) -> Result<Board, DslError> {
    let name = raw.name.clone();
    let err = |m: &str| board_err(&name, m);

    if name.trim().is_empty() {
        return Err(err("`name` is empty"));
    }
    let gap = raw.gap.unwrap_or(1.0);
    let margin = raw.margin.unwrap_or(8.0);
    let u = raw.unit;
    if !(gap >= 0.0 && margin >= 0.0) {
        return Err(err("`gap` and `margin` can't be negative"));
    }
    if !(u.max_mm > 0.0 && u.min_mm >= 0.0 && u.row > 0.0 && u.row_max >= u.row) {
        return Err(err("`unit` needs max_mm > 0, min_mm >= 0, row > 0 and row_max >= row"));
    }
    if !(0.0..1.0).contains(&raw.trackpad.share) {
        return Err(err("`trackpad.share` must be at least 0 and below 1"));
    }
    match raw.halves.len() {
        1 | 2 => {}
        _ => return Err(err("a board has one or two `[[half]]` tables")),
    }
    if raw.halves.len() == 2 && raw.halves[0].side == raw.halves[1].side {
        return Err(err("the two halves need different sides"));
    }

    let halves = raw.halves.iter().map(|h| half_from_raw(&name, h, raw.columns)).collect::<Result<Vec<_>, _>>()?;
    let reserves = raw.reserves.into_iter().map(|r| reserve_from_raw(&name, r)).collect::<Result<Vec<_>, _>>()?;
    let layers = layers_from_raw(&name, &raw.layers)?;

    Ok(Board {
        name: raw.name,
        fit: raw.fit,
        unit: u,
        gap,
        margin,
        halves,
        reserves,
        trackpad: raw.trackpad,
        stick: raw.stick,
        camera_button: raw.camera_button,
        layers,
        inherits_layers: raw.inherits_layers,
    })
}

fn reserve_from_raw(board: &str, r: RawReserve) -> Result<Reserve, DslError> {
    let area = match (r.edge, r.corner, r.size) {
        (Some(edge), None, RawSize::One(size)) => ReserveArea::Edge { edge, size },
        (None, Some(corner), RawSize::One(s)) => ReserveArea::Corner { corner, width: s, height: s },
        (None, Some(corner), RawSize::Two([width, height])) => ReserveArea::Corner { corner, width, height },
        (Some(_), None, RawSize::Two(_)) => {
            return Err(board_err(board, format!("reserve `{}`: an edge strip's size is one number", r.name)));
        }
        _ => return Err(board_err(board, format!("reserve `{}`: give exactly one of `edge` or `corner`", r.name))),
    };
    let positive = match area {
        ReserveArea::Edge { size, .. } => size > 0.0,
        ReserveArea::Corner { width, height, .. } => width > 0.0 && height > 0.0,
    };
    if !positive {
        return Err(board_err(board, format!("reserve `{}`: sizes must be positive", r.name)));
    }
    Ok(Reserve { name: r.name, area })
}

fn layers_from_raw(board: &str, raw: &BTreeMap<String, BTreeMap<String, String>>) -> Result<Layers, DslError> {
    raw.iter()
        .map(|(layer_name, entries)| {
            let layer = LayerName::from_name(layer_name)
                .ok_or_else(|| board_err(board, format!("unknown layer `{layer_name}` (use `sym` or `num`)")))?;
            let map = entries
                .iter()
                .map(|(key_name, value)| {
                    let key = KeyId::from_name(key_name)
                        .ok_or_else(|| board_err(board, format!("layer {layer_name}: unknown key `{key_name}`")))?;
                    let target = layer_target(value).ok_or_else(|| {
                        board_err(
                            board,
                            format!("layer {layer_name}: `{key_name} = {value:?}` types nothing myBoard knows"),
                        )
                    })?;
                    Ok((key, target))
                })
                .collect::<Result<BTreeMap<_, _>, DslError>>()?;
            Ok((layer, map))
        })
        .collect()
}

/// A layer value: one character (`"!"`) or a key name (`"esc"`).
fn layer_target(value: &str) -> Option<LayerTarget> {
    let mut chars = value.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) => KeyId::for_char(c).map(|_| LayerTarget::Char(c)),
        _ => KeyId::from_name(value).map(LayerTarget::Key),
    }
}

// ---------------------------------------------------------------------------------------------
// Rows: "esc 1 2 3", "shift:2 z x", "enter:2x2", "up/top down/bottom", "left/l right/r"
// ---------------------------------------------------------------------------------------------

/// One key as written in a row, before it has a column.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Token {
    key: KeyId,
    width: f64,
    height: usize,
    part: Part,
}

/// Reads `id[:w[xh]][/part]`.
fn parse_token(tok: &str) -> Result<Token, String> {
    let (main, part) = match tok.split_once('/') {
        None => (tok, Part::Whole),
        Some((m, p)) => (
            m,
            match p {
                "top" => Part::Top,
                "bottom" => Part::Bottom,
                "l" => Part::Left,
                "r" => Part::Right,
                _ => return Err(format!("`{tok}`: the part after `/` is top, bottom, l or r")),
            },
        ),
    };
    let (name, size) = main.split_once(':').unwrap_or((main, "1"));
    let key = KeyId::from_name(name).ok_or_else(|| format!("unknown key `{name}`"))?;
    let (w, h) = size.split_once('x').unwrap_or((size, "1"));
    let width: f64 = w.parse().map_err(|_| format!("`{tok}`: width `{w}` isn't a number"))?;
    let height: usize = h.parse().map_err(|_| format!("`{tok}`: height `{h}` isn't a whole number"))?;
    if width.is_nan() || width <= 0.0 || height == 0 {
        return Err(format!("`{tok}`: sizes must be positive"));
    }
    if height > 1 && part != Part::Whole {
        return Err(format!("`{tok}`: a half-slot key can't be taller than one row"));
    }
    Ok(Token { key, width, height, part })
}

/// Column ranges `[start, end)` in each row already taken by a tall key from a row above.
type Blocked = Vec<Vec<(f64, f64)>>;

/// Moves `col` past any blocked range that starts at (or covers) it.
fn skip_blocked(col: f64, blocked: &[(f64, f64)]) -> f64 {
    const E: f64 = 1e-9;
    match blocked.iter().find(|(s, e)| *s <= col + E && col < *e - E) {
        Some(&(_, end)) => skip_blocked(end, blocked),
        None => col,
    }
}

fn half_from_raw(board: &str, raw: &RawHalf, default_columns: Option<f64>) -> Result<Half, DslError> {
    let side = raw.side.name();
    let columns = raw
        .columns
        .or(default_columns)
        .ok_or_else(|| board_err(board, format!("{side} half: give `columns` (on the board or the half)")))?;
    if raw.rows.is_empty() {
        return Err(board_err(board, format!("{side} half has no rows")));
    }
    let row_err = |row: usize, message: String| DslError::Row { board: board.to_string(), side, row: row + 1, message };

    // Walk the rows top to bottom, carrying the columns tall keys block in the rows below.
    let start: (Vec<Slot>, Blocked) = (Vec::new(), vec![Vec::new(); raw.rows.len()]);
    let (slots, _) = raw.rows.iter().enumerate().try_fold(start, |(mut slots, mut blocked), (r, text)| {
        let tokens =
            text.split_whitespace().map(parse_token).collect::<Result<Vec<_>, _>>().map_err(|m| row_err(r, m))?;
        let placed = place_row(r, &tokens, &blocked[r], columns).map_err(|m| row_err(r, m))?;
        // A key taller than one row blocks its columns in the rows below it.
        for s in placed.iter().filter(|s| s.height > 1) {
            if r + s.height > raw.rows.len() {
                return Err(row_err(
                    r,
                    format!("`{}` is {} rows tall but the half ends first", s.key.name(), s.height),
                ));
            }
            for below in &mut blocked[r + 1..r + s.height] {
                below.push((s.col, s.col + s.width));
            }
        }
        slots.extend(placed);
        Ok((slots, blocked))
    })?;

    Ok(Half { side: raw.side, anchor: raw.anchor, columns, rows: raw.rows.len(), slots })
}

/// Gives each key in one row its column, left to right, flowing around blocked columns, and
/// checks the row ends exactly at `columns`.
fn place_row(row: usize, tokens: &[Token], blocked: &[(f64, f64)], columns: f64) -> Result<Vec<Slot>, String> {
    // State while walking the row: the next free column, and an open half-slot waiting for its
    // partner (`up/top` waits for `down/bottom`).
    struct Walk {
        col: f64,
        open: Option<(Part, f64, f64)>,
        slots: Vec<Slot>,
    }
    let start = Walk { col: skip_blocked(0.0, blocked), open: None, slots: Vec::new() };

    let end = tokens.iter().try_fold(start, |mut w, t| {
        let slot = |col| Slot { key: t.key, col, row, width: t.width, height: t.height, part: t.part };
        match (t.part, w.open) {
            (Part::Whole, None) => {
                w.slots.push(slot(w.col));
                w.col = skip_blocked(w.col + t.width, blocked);
            }
            (Part::Top | Part::Left, None) => {
                // The first of a pair: take the slot, but don't move on until its partner comes.
                w.slots.push(slot(w.col));
                w.open = Some((t.part, w.col, t.width));
            }
            (Part::Bottom, Some((Part::Top, col, width))) | (Part::Right, Some((Part::Left, col, width)))
                if (width - t.width).abs() < 1e-9 =>
            {
                w.slots.push(slot(col));
                w.open = None;
                w.col = skip_blocked(col + width, blocked);
            }
            _ => {
                return Err(format!(
                    "`{}`: half-slot keys come in pairs of the same width: x/top then y/bottom, or x/l then y/r",
                    t.key.name()
                ));
            }
        }
        Ok(w)
    })?;

    if end.open.is_some() {
        return Err("a half-slot key is missing its partner".into());
    }
    if (end.col - columns).abs() > 1e-9 {
        return Err(format!("adds up to {} units; the half is {columns} wide", end.col));
    }
    Ok(end.slots)
}

// ---------------------------------------------------------------------------------------------
// The library: every board, inheritance resolved, plus which posture uses which
// ---------------------------------------------------------------------------------------------

/// How the device is being held; each picks a board (see `style/boards/index.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Posture {
    /// A phone held sideways.
    Slab,
    /// A phone held upright.
    OneHanded,
    /// The Duo opened flat, a half per panel.
    DuoOpen,
    /// The Duo folded shut: its outer screen.
    DuoClosed,
    /// The Duo opened, its back screen used as the trackpad and the front all keys.
    DuoThumbs,
    /// An iPad.
    Pad,
}

impl Posture {
    pub const ALL: [Posture; 6] =
        [Posture::Slab, Posture::OneHanded, Posture::DuoOpen, Posture::DuoClosed, Posture::DuoThumbs, Posture::Pad];

    pub fn name(self) -> &'static str {
        match self {
            Posture::Slab => "slab",
            Posture::OneHanded => "one-handed",
            Posture::DuoOpen => "duo-open",
            Posture::DuoClosed => "duo-closed",
            Posture::DuoThumbs => "duo-thumbs",
            Posture::Pad => "pad",
        }
    }

    pub fn from_name(s: &str) -> Option<Posture> {
        Posture::ALL.into_iter().find(|p| p.name() == s)
    }
}

/// Every board, checked, with layers inherited, and the posture index.
#[derive(Debug, Clone, PartialEq)]
pub struct Library {
    boards: BTreeMap<String, Board>,
    postures: BTreeMap<Posture, String>,
}

impl Library {
    /// Reads every board file and (optionally) the posture index. Fails on the first problem.
    pub fn new(board_sources: &[&str], index_source: Option<&str>) -> Result<Library, DslError> {
        // 1. Parse each file on its own.
        let parsed = board_sources
            .iter()
            .map(|src| Board::parse(src).map(|b| (b.name.clone(), b)))
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        if parsed.len() != board_sources.len() {
            return Err(DslError::Index("two board files share a `name`".into()));
        }

        // 2. Resolve inherited layers, then check every board can type all of ASCII.
        let boards = parsed
            .values()
            .map(|b| {
                let layers = resolved_layers(&b.name, &parsed, 0)?;
                let board = Board { layers, ..b.clone() };
                let missing = reach::missing_printable(&board);
                if !missing.is_empty() {
                    let list: String = missing.iter().collect();
                    return Err(board_err(&b.name, format!("can't type {list:?} (add them to a layer)")));
                }
                Ok((b.name.clone(), board))
            })
            .collect::<Result<BTreeMap<_, _>, DslError>>()?;

        // 3. The posture index: every name must be a posture, every board must exist.
        let postures = match index_source {
            None => BTreeMap::new(),
            Some(src) => {
                let raw: BTreeMap<String, String> = toml::from_str(src).map_err(|e| DslError::Toml(e.to_string()))?;
                raw.into_iter()
                    .map(|(p, b)| {
                        let posture =
                            Posture::from_name(&p).ok_or_else(|| DslError::Index(format!("unknown posture `{p}`")))?;
                        if !boards.contains_key(&b) {
                            return Err(DslError::Index(format!("`{p}` names board `{b}`, which doesn't exist")));
                        }
                        Ok((posture, b))
                    })
                    .collect::<Result<_, _>>()?
            }
        };

        Ok(Library { boards, postures })
    }

    /// The boards and index that ship with myBoard ([`crate::builtin`]). They're checked by the
    /// tests, so this can't fail in a released build.
    pub fn builtin() -> Library {
        Library::new(crate::builtin::BOARDS, Some(crate::builtin::INDEX)).expect("the built-in boards are valid")
    }

    pub fn board(&self, name: &str) -> Option<&Board> {
        self.boards.get(name)
    }

    pub fn boards(&self) -> impl Iterator<Item = &Board> {
        self.boards.values()
    }

    /// The board a posture uses, from the index.
    pub fn for_posture(&self, p: Posture) -> Option<&Board> {
        self.postures.get(&p).and_then(|name| self.boards.get(name))
    }
}

/// A board's layers with everything it inherits underneath its own entries.
fn resolved_layers(name: &str, parsed: &BTreeMap<String, Board>, depth: usize) -> Result<Layers, DslError> {
    let board = parsed.get(name).ok_or_else(|| board_err(name, "no such board to inherit layers from"))?;
    let base = match &board.inherits_layers {
        None => Layers::new(),
        Some(_) if depth > 8 => return Err(board_err(name, "`inherits_layers` goes round in a circle")),
        Some(parent) => resolved_layers(parent, parsed, depth + 1)?,
    };
    // Overlay: start from the parent's layers, then this board's entries win.
    Ok(board.layers.iter().fold(base, |mut acc, (layer, entries)| {
        acc.entry(*layer).or_default().extend(entries.iter().map(|(k, v)| (*k, *v)));
        acc
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(rows_left: &str, extra: &str) -> Result<Board, DslError> {
        Board::parse(&format!("name = \"t\"\ncolumns = 3\n{extra}\n[[half]]\nside = \"left\"\nrows = [{rows_left}]\n"))
    }

    #[test]
    fn rows_must_add_up() {
        assert!(board("\"a b c\"", "").is_ok());
        let e = board("\"a b\"", "").unwrap_err();
        assert!(e.to_string().contains("row 1") && e.to_string().contains("adds up to 2"), "{e}");
        assert!(board("\"a:2 b\"", "").is_ok());
    }

    #[test]
    fn unknown_keys_are_refused() {
        let e = board("\"a b nope\"", "").unwrap_err();
        assert!(e.to_string().contains("unknown key `nope`"), "{e}");
    }

    #[test]
    fn a_tall_key_blocks_the_row_below() {
        // Return 2 wide and 2 tall at the right; the row below flows around it.
        let b = board("\"a enter:2x2\", \"b\"", "").unwrap();
        let enter = b.halves[0].slots.iter().find(|s| s.key == KeyId::Enter).unwrap();
        assert_eq!((enter.col, enter.width, enter.height), (1.0, 2.0, 2));
        let bkey = b.halves[0].slots.iter().find(|s| s.key == KeyId::B).unwrap();
        assert_eq!((bkey.col, bkey.row), (0.0, 1));
        // ...and must fit in the half.
        assert!(board("\"a enter:2x2\"", "").is_err());
        // A tall key in the middle: the row below skips over it.
        let m = board("\"a enter:1x2 c\", \"b d\"", "").unwrap();
        let d = m.halves[0].slots.iter().find(|s| s.key == KeyId::D).unwrap();
        assert_eq!(d.col, 2.0);
    }

    #[test]
    fn half_slot_keys_pair_up() {
        let b = board("\"a up/top down/bottom b\"", "").unwrap();
        let s = &b.halves[0].slots;
        assert_eq!(s[1].col, s[2].col);
        assert_eq!((s[1].part, s[2].part), (Part::Top, Part::Bottom));
        assert!(board("\"a up/top b c\"", "").is_err());
        assert!(board("\"a left/l right/bottom b\"", "").is_err());
    }

    #[test]
    fn layers_take_characters_or_key_names() {
        let b = board("\"a b c\"", "[layer.sym]\na = \"!\"\n[layer.num]\nb = \"esc\"").unwrap();
        assert_eq!(b.layers[&LayerName::Sym][&KeyId::A], LayerTarget::Char('!'));
        assert_eq!(b.layers[&LayerName::Num][&KeyId::B], LayerTarget::Key(KeyId::Esc));
        assert!(board("\"a b c\"", "[layer.fn]\na = \"!\"").is_err());
        assert!(board("\"a b c\"", "[layer.sym]\na = \"é\"").is_err());
    }

    #[test]
    fn reserves_need_one_place() {
        let ok = "[[reserve]]\nname = \"cam\"\ncorner = \"bottom-right\"\nsize = [40, 30]";
        let b = board("\"a b c\"", ok).unwrap();
        assert_eq!(b.reserves[0].area, ReserveArea::Corner { corner: Corner::BottomRight, width: 40.0, height: 30.0 });
        assert!(board("\"a b c\"", "[[reserve]]\nname = \"x\"\nsize = 3").is_err());
        assert!(board("\"a b c\"", "[[reserve]]\nname = \"x\"\nedge = \"top\"\nsize = [1, 2]").is_err());
    }

    #[test]
    fn unknown_fields_are_typos() {
        assert!(board("\"a b c\"", "colums = 3").is_err());
    }

    #[test]
    fn the_builtin_library_loads_and_inherits_layers() {
        let lib = Library::builtin();
        let closed = lib.board("duo-closed").unwrap();
        // duo-closed inherits split's Sym layer.
        assert_eq!(closed.layers[&LayerName::Sym][&KeyId::Q], LayerTarget::Char('!'));
        for p in Posture::ALL {
            assert!(lib.for_posture(p).is_some(), "{p:?} has no board");
        }
    }
}
