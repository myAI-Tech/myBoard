//! The input-mode reducer: touches in, messages out.
//!
//! [`reduce`] takes the current [`InputState`] and one [`Event`] (a touch, a frame tick, or a
//! mode button) and returns the *new* state plus what to do ([`Output`]: messages to send to
//! the host, haptic ticks). It never touches the screen or the network: the app feeds it
//! touches (with the [`Zone`] each started in, from [`crate::layout::Layout::zone_at`]) and
//! sends whatever comes out. That makes every behaviour below testable as plain data.
//!
//! **Keyboard mode.** A finger down on a key sends key-down; lifting it sends key-up. Any
//! number of keys at once (rollover). Modifiers stay held while pressed. A quick double tap on
//! Shift locks caps. A held key repeats. Sym and Num switch layers (from the board file).
//! The space bar is the exception: it types when it lifts, because holding it still for a
//! moment turns the keys into a trackpad (as on iPhone), and then it types nothing.
//!
//! **Trackpad mode.** A finger that starts off the keys and travels past the drag threshold
//! flips the whole surface into the trackpad (so do two fingers dragging together on keys).
//! Then key taps are ignored: one finger moves the pointer (faster moves go further), a tap
//! clicks, a two-finger tap right-clicks, two fingers scroll, and holding a click button while
//! moving drags. After the idle delay with no finger down it flips back to keys, unless
//! Trackpad was chosen by hand.
//!
//! **The pointing stick.** A finger on the red ring round the camera (on boards with one)
//! steers instead of dragging: roll it a little off where it landed and the pointer keeps
//! moving that way every frame, faster the further it rolled, until it lifts. A quick tap
//! clicks. It works in either mode and never flips the keys into the trackpad.
//!
//! Ported from Duo Keys' `InputModes.swift`.

use crate::bubbles::{BubbleKind, FEWEST_FINGERS, MOST_FINGERS};
use crate::dsl::{LayerName, Layers};
use crate::geometry::Point;
use crate::holds::{HOLD_ACTION, Holds};
use crate::keys::{KeyId, Modifiers};
use crate::layout::Zone;
use crate::protocol::{Direction, Message, MouseButton};
use crate::rearpad::Thumbs;
use crate::theme::Feel;
use crate::tiles::Action;
use std::collections::{BTreeMap, BTreeSet};

/// Keys or trackpad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Keyboard,
    Trackpad,
}

/// Where a touch is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Began,
    Moved,
    Ended,
    Cancelled,
}

/// What the reducer is told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// A touch: its id, phase, position, time (seconds), and the zone it started in (read only
    /// at `Began`).
    Touch { id: u32, phase: Phase, at: Point, time: f64, zone: Zone },
    /// Once a frame: key repeat and the idle revert.
    Tick(f64),
    /// The Keyboard / Trackpad buttons.
    ChooseMode(Mode),
    /// Show one layer: plain letters (`None`), Sym or Num. From a gesture (see
    /// [`crate::gestures`]); the Sym and Num keys still toggle as before.
    ChooseLayer(Option<LayerName>),
    /// Go to the next layer this board has: letters, then Sym, then Num, then letters again.
    NextLayer,
}

/// What the app does as a result.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    Send(Message),
    /// A small haptic tick (a key went down).
    Haptic,
    /// A slide across the letters (swipe typing), finger down to lift: the app finds the
    /// word it spells (`crate::glide::decode`, which needs the keys' places) and types it.
    Glide(Vec<Point>),
    /// Switch to the next quick style (a hold key or button set to [`Action::NextStyle`]).
    /// The app changes its own arrangement; nothing goes to the computer.
    NextStyle,
}

/// The numbers behind the feel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    /// Travel that turns a touch off the keys into a trackpad drag, points.
    pub drag_threshold: f64,
    /// Seconds with no finger down before auto-trackpad goes back to keys.
    pub idle_delay: f64,
    /// Seconds before a held key starts repeating, and between repeats.
    pub repeat_delay: f64,
    pub repeat_interval: f64,
    /// A tap: shorter than this (and moved less than the drag threshold).
    pub tap_time: f64,
    /// Two Shift taps within this lock caps.
    pub double_tap_time: f64,
    /// Points on the host per point of finger travel, moving slowly.
    pub pointer_gain: f64,
    /// Seconds the space bar is held before the keys become a trackpad.
    pub hold_to_trackpad: f64,
    /// How much faster quick flicks go (0 none, 1 normal, 2 a lot).
    pub acceleration: f64,
    /// The finger speed (points per second) halfway up the acceleration curve.
    pub acceleration_knee: f64,
    /// The pointing stick: a roll shorter than `stick_dead` points is a resting finger; at
    /// `stick_full` points the pointer moves `stick_speed` host points a second.
    pub stick_dead: f64,
    pub stick_full: f64,
    pub stick_speed: f64,
    /// Shift as a toggle: a tap shifts the next key only (two taps still lock caps), instead
    /// of shifting only while it's held.
    pub shift_toggles: bool,
    /// Swipe typing: a finger sliding from a letter across the others types a word
    /// ([`Output::Glide`], [`crate::glide`]). Letters then type as they lift (or as the next
    /// key goes down), so a slide never types its first letter.
    pub glide: bool,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning {
            drag_threshold: 6.0,
            idle_delay: 0.8,
            repeat_delay: 0.45,
            repeat_interval: 0.05,
            tap_time: 0.25,
            double_tap_time: 0.35,
            pointer_gain: 1.6,
            hold_to_trackpad: 0.5,
            acceleration: 1.0,
            acceleration_knee: 700.0,
            stick_dead: 1.5,
            stick_full: 18.0,
            stick_speed: 1400.0,
            shift_toggles: false,
            glide: false,
        }
    }
}

impl Tuning {
    /// The default tuning with the theme's `[feel]` applied.
    pub fn from_feel(feel: &Feel) -> Tuning {
        Tuning {
            drag_threshold: feel.drag_threshold_pt,
            idle_delay: feel.idle_revert_s,
            pointer_gain: feel.pointer_speed,
            acceleration: feel.acceleration,
            ..Tuning::default()
        }
    }
}

/// What one finger is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Finger {
    /// Holding a key. `sent` is the key actually sent after layers; `shift` says what a layer
    /// does to Shift (`?` is Shift + `/`). `start`/`last` spot a two-finger drag on keys.
    /// `waiting`: a handle key (G, H, 1, 0) or a hold key (see [`crate::holds`]) not typed
    /// yet (see [`is_handle_key`]); on Sym, held alone since it went down.
    Key {
        key: KeyId,
        sent: KeyId,
        shift: ShiftRule,
        down_at: f64,
        last_repeat: f64,
        start: Point,
        last: Point,
        waiting: bool,
    },
    /// Sliding across the letters to type a word (swipe typing); its track is in
    /// `InputState::glide_path`.
    Glide,
    /// On the space bar. It types when it lifts; held still for `hold_to_trackpad` it turns
    /// the keys into a trackpad instead (as holding the space bar does on iPhone).
    Space { down_at: f64, start: Point, last: Point },
    /// Off the keys, not moved far enough yet to decide.
    Pending { start: Point, zone: Zone, time: f64 },
    /// Moving the pointer (or one of two scrolling fingers).
    Pointer { last: Point, start: Point, time: f64, moved: bool },
    /// On the pointing stick: `origin` where it landed, `last` where it has rolled to, `tick`
    /// the last frame it moved the pointer.
    Stick { origin: Point, last: Point, down_at: f64, tick: f64, moved: bool },
    /// On a key in the free glass (a Touch Bar key, Cmd+Space). Like the space bar, it types
    /// when it lifts; held still for `hold_to_trackpad` it becomes the trackpad instead.
    TileKey { usage: u16, mods: Modifiers, down_at: f64, start: Point, last: Point },
    /// Holding a click button (drags when it moves).
    ClickButton { button: MouseButton, last: Point },
    /// Holding a bubble (`crate::bubbles`). `anchor` is where the held finger last changed
    /// the Fingers bubble's count, so sliding it on changes it again.
    Bubble { kind: BubbleKind, down_at: f64, start: Point, anchor: Point },
    /// Another finger while the Fingers bubble is held: it swipes as that many fingers, once
    /// (`done`), or scrolls with two.
    Swiping { start: Point, last: Point, done: bool },
    /// Ignored until it lifts.
    Ignored,
}

/// Everything the reducer remembers between events.
#[derive(Debug, Clone, PartialEq)]
pub struct InputState {
    pub tuning: Tuning,
    /// Trackpad chosen by hand: stays until Keyboard is chosen.
    manual_trackpad: bool,
    /// Flipped to trackpad by a drag: reverts after the idle delay.
    auto_trackpad: bool,
    /// Fingers down, by touch id. A `BTreeMap` so key repeats come out in a fixed order.
    fingers: BTreeMap<u32, Finger>,
    pub caps_lock: bool,
    /// Shift tapped with `shift_toggles` on: the next key is shifted, then this clears.
    pub shift_once: bool,
    /// Layers switched on.
    pub sym: bool,
    pub num: bool,
    /// When Shift last went up after a quick tap (for the double tap that locks caps).
    last_shift_tap: Option<f64>,
    /// Seconds between the last two pointer samples (for the finger's speed), and when the
    /// last one was.
    sample_gap: f64,
    last_sample_time: Option<f64>,
    /// When a finger last moved on, or left, the trackpad.
    last_pointer_time: f64,
    /// Most fingers on the trackpad during this gesture (two-finger tap = right click).
    gesture_fingers: usize,
    /// Keys that do something else held a moment alone (Sym: emoji).
    pub holds: Holds,
    /// Modifiers locked on by a tap on a bubble, until the next tap.
    pub latched: Modifiers,
    /// How many fingers the Fingers bubble makes another finger count as.
    pub bubble_fingers: u8,
    /// The track of the finger swipe typing (`Finger::Glide`), down to now.
    glide_path: Vec<Point>,
}

impl Default for InputState {
    fn default() -> Self {
        InputState::new(Tuning::default())
    }
}

impl InputState {
    pub fn new(tuning: Tuning) -> InputState {
        InputState {
            tuning,
            manual_trackpad: false,
            auto_trackpad: false,
            fingers: BTreeMap::new(),
            caps_lock: false,
            shift_once: false,
            sym: false,
            num: false,
            last_shift_tap: None,
            sample_gap: 1.0 / 60.0,
            last_sample_time: None,
            last_pointer_time: 0.0,
            gesture_fingers: 0,
            holds: Holds::builtin(),
            latched: Modifiers::NONE,
            bubble_fingers: 3,
            glide_path: Vec::new(),
        }
    }

    pub fn mode(&self) -> Mode {
        if self.manual_trackpad || self.auto_trackpad { Mode::Trackpad } else { Mode::Keyboard }
    }

    /// Modifiers held right now: modifier keys down, plus caps lock as Shift.
    pub fn modifiers(&self) -> Modifiers {
        let held = self.fingers.values().filter_map(|f| match f {
            Finger::Key { key, .. } => key.modifier(),
            Finger::Bubble { kind: BubbleKind::Mods(m), .. } => Some(*m),
            _ => None,
        });
        let caps = (self.caps_lock || self.shift_once).then_some(Modifiers::SHIFT);
        held.chain(caps).fold(self.latched, Modifiers::union)
    }

    /// The Fingers bubble is being held.
    fn fingers_bubble_held(&self) -> bool {
        self.fingers.values().any(|f| matches!(f, Finger::Bubble { kind: BubbleKind::Fingers, .. }))
    }

    /// The layer showing: `None` for plain letters, or Sym / Num (Num wins if both are on).
    pub fn layer(&self) -> Option<LayerName> {
        if self.num {
            Some(LayerName::Num)
        } else if self.sym {
            Some(LayerName::Sym)
        } else {
            None
        }
    }

    /// Thumbs resting on the front *off the keys* (in the margins, on the hinge), left or right
    /// of `middle_x`. The app passes this to the rear trackpad (`RearEvent::Thumbs`). A thumb on
    /// a key doesn't count: it has already typed that key.
    pub fn thumbs_off_keys(&self, middle_x: f64) -> Thumbs {
        self.fingers.values().fold(Thumbs::default(), |held, f| match f {
            Finger::Pending { start, .. } if start.x < middle_x => Thumbs { left: true, ..held },
            Finger::Pending { .. } => Thumbs { right: true, ..held },
            _ => held,
        })
    }

    /// Keys held right now, with their touches (for `handles::pair_held`).
    pub fn held_keys(&self) -> Vec<crate::handles::Held> {
        self.fingers
            .iter()
            .filter_map(|(&id, f)| match *f {
                Finger::Key { key, down_at, start, last, .. } => {
                    Some(crate::handles::Held { id, key, down_at, start, last })
                }
                _ => None,
            })
            .collect()
    }

    /// Keys held, for drawing them pressed.
    pub fn pressed(&self) -> BTreeSet<KeyId> {
        self.fingers
            .values()
            .filter_map(|f| match f {
                Finger::Key { key, .. } => Some(*key),
                Finger::Space { .. } => Some(KeyId::Space),
                _ => None,
            })
            .collect()
    }
}

/// The reducer. Returns the next state and what to do; `state` itself is never changed.
///
/// Internally it copies the state and lets small helper methods update that copy (they're
/// `&mut self`): the mutation never escapes this call.
pub fn reduce(state: &InputState, event: &Event, layers: &Layers) -> (InputState, Vec<Output>) {
    let mut s = state.clone();
    let out = match *event {
        Event::ChooseMode(m) => {
            s.manual_trackpad = m == Mode::Trackpad;
            s.auto_trackpad = false;
            s.last_pointer_time = 0.0;
            Vec::new()
        }
        Event::ChooseLayer(layer) => {
            s.show_layer(layer);
            Vec::new()
        }
        Event::NextLayer => {
            // The cycle: letters, then each layer the board has, in order.
            let cycle: Vec<Option<LayerName>> = std::iter::once(None)
                .chain([LayerName::Sym, LayerName::Num].map(Some))
                .filter(|l| l.is_none_or(|n| layers.contains_key(&n)))
                .collect();
            let now = cycle.iter().position(|l| *l == s.layer()).unwrap_or(0);
            s.show_layer(cycle[(now + 1) % cycle.len()]);
            Vec::new()
        }
        Event::Tick(t) => s.tick(t),
        Event::Touch { id, phase, at, time, zone } => match phase {
            // Anything but a handle key going down types the handle keys still waiting first, and
            // so does any finger lifting (only those that went down before it, for a handle key):
            // the computer gets the keys in the order they were pressed.
            Phase::Began => {
                let handle_key = matches!(zone, Zone::Key(k) if is_handle_key(k));
                let mut out = if handle_key { Vec::new() } else { s.type_waiting(time, |_, _, _| true) };
                out.extend(s.begin(id, at, time, zone, layers));
                out
            }
            Phase::Moved => s.moved(id, at, time),
            Phase::Ended => {
                let mine = match s.fingers.get(&id) {
                    Some(Finger::Key { waiting: true, down_at, .. }) => Some(*down_at),
                    _ => None,
                };
                let mut out = s.type_waiting(time, |other, _, down_at| other != id && mine.is_none_or(|m| down_at < m));
                out.extend(s.end(id, time, false, layers));
                out
            }
            Phase::Cancelled => s.end(id, time, true, layers),
        },
    };
    (s, out)
}

/// One frame of the pointing stick: a finger rolled (`dx`, `dy`) points off where it landed,
/// held for `dt` seconds. Speed grows with the roll's square (fine control near the middle,
/// quick across the screen at full lean), and nothing moves inside the dead zone.
pub fn stick_move(dx: f64, dy: f64, dt: f64, tuning: &Tuning) -> Option<Message> {
    let lean = dx.hypot(dy);
    if lean <= tuning.stick_dead {
        return None;
    }
    let push = ((lean - tuning.stick_dead) / (tuning.stick_full - tuning.stick_dead)).min(1.5);
    let step = tuning.stick_speed * push * push * dt.clamp(0.0, 1.0 / 20.0) / lean;
    Some(Message::Pointer { dx: (dx * step) as f32, dy: (dy * step) as f32 })
}

/// Pointer motion with acceleration, for a finger movement of (dx, dy) over `dt` seconds. The
/// gain rises smoothly from `pointer_gain` (slow) to `pointer_gain * (1 + 2.5 * acceleration)`
/// (fast), halfway at `acceleration_knee` points per second.
pub fn pointer_move(dx: f64, dy: f64, dt: f64, tuning: &Tuning) -> Message {
    let gap = dt.clamp(1.0 / 480.0, 1.0 / 30.0);
    let speed = dx.hypot(dy) / gap;
    let (s2, knee2) = (speed * speed, tuning.acceleration_knee * tuning.acceleration_knee);
    let curve = if s2 + knee2 > 0.0 { s2 / (s2 + knee2) } else { 0.0 };
    let k = tuning.pointer_gain * (1.0 + 2.5 * tuning.acceleration * curve);
    Message::Pointer { dx: (dx * k) as f32, dy: (dy * k) as f32 }
}

/// The keys that pair up as handles (G+H, 1+0, `crate::handles`). Each waits to be typed,
/// so a pair held to resize the board types nothing: it goes down when it lifts (a tap), when
/// any other key goes down (so typing order holds), or when it has been held a while alone
/// ([`WAIT_MAX`], so a held G still repeats). Two that become handles are never typed.
pub fn is_handle_key(k: KeyId) -> bool {
    matches!(k, KeyId::G | KeyId::H | KeyId::Digit1 | KeyId::Digit0)
}

/// The other key of a handle pair.
fn partner(k: KeyId) -> Option<KeyId> {
    match k {
        KeyId::G => Some(KeyId::H),
        KeyId::H => Some(KeyId::G),
        KeyId::Digit1 => Some(KeyId::Digit0),
        KeyId::Digit0 => Some(KeyId::Digit1),
        _ => None,
    }
}

/// How far (in drag thresholds) a finger slides on the Fingers bubble to change its count by
/// one, and how far another finger goes before it's a swipe.
const SCRUB_STEPS: f64 = 3.0;
const SWIPE_TRAVEL: f64 = 4.0;

/// A waiting handle key held this long (seconds) is typed: longer than a pair takes to become
/// handles (`handles::HOLD`), so only a key held alone gets there.
const WAIT_MAX: f64 = crate::handles::HOLD * 1.5;

fn key_msg(usage: u16, mods: Modifiers, down: bool) -> Output {
    Output::Send(Message::Key { usage, mods, down })
}

fn button_msg(button: MouseButton, down: bool) -> Output {
    Output::Send(Message::Button { button, down })
}

/// What a layer does to Shift for the key it sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShiftRule {
    /// Shift as the person is holding it (most keys).
    AsHeld,
    /// Shift on: the character needs it (Sym's `?` is Shift + `/`).
    On,
    /// Shift off: the Shift layer's character doesn't need it (Shift + `/` types `\`, so the
    /// held Shift mustn't turn it into `|`).
    Off,
}

fn with_shift(m: Modifiers, rule: ShiftRule) -> Modifiers {
    match rule {
        ShiftRule::AsHeld => m,
        ShiftRule::On => m | Modifiers::SHIFT,
        ShiftRule::Off => m.without(Modifiers::SHIFT),
    }
}

// The helpers below update the reducer's private copy of the state (see `reduce`).
impl InputState {
    fn pointer_count(&self) -> usize {
        self.fingers.values().filter(|f| matches!(f, Finger::Pointer { .. })).count()
    }

    fn has_pointer_fingers(&self) -> bool {
        self.fingers.values().any(|f| matches!(f, Finger::Pointer { .. } | Finger::ClickButton { .. }))
    }

    fn show_layer(&mut self, layer: Option<LayerName>) {
        self.sym = layer == Some(LayerName::Sym);
        self.num = layer == Some(LayerName::Num);
    }

    /// The key actually typed through the Num, Sym and Shift layers, and what to do with Shift.
    fn layered(&self, k: KeyId, layers: &Layers) -> (KeyId, ShiftRule) {
        let through = |name: LayerName| layers.get(&name).and_then(|m| m.get(&k)).and_then(|t| t.key_and_shift());
        // Num and Sym add Shift when their character needs it, and otherwise leave it as held.
        let add = |(key, shift): (KeyId, bool)| (key, if shift { ShiftRule::On } else { ShiftRule::AsHeld });
        let num = if self.num { through(LayerName::Num).map(add) } else { None };
        let sym = || if self.sym { through(LayerName::Sym).map(add) } else { None };
        // The Shift layer decides Shift exactly: its character replaces the shifted one.
        let shifted = || {
            let held = self.modifiers().contains(Modifiers::SHIFT);
            let exact = |(key, shift): (KeyId, bool)| (key, if shift { ShiftRule::On } else { ShiftRule::Off });
            if held { through(LayerName::Shift).map(exact) } else { None }
        };
        num.or_else(sym).or_else(shifted).unwrap_or((k, ShiftRule::AsHeld))
    }

    /// Notes a pointer sample's time (for the finger's speed).
    fn sample(&mut self, t: f64) {
        self.sample_gap = t - self.last_sample_time.unwrap_or(t - 1.0 / 60.0);
        self.last_sample_time = Some(t);
    }

    fn pointer(&self, dx: f64, dy: f64) -> Output {
        Output::Send(pointer_move(dx, dy, self.sample_gap, &self.tuning))
    }

    /// A pointer finger joins the gesture.
    fn add_pointer(&mut self, id: u32, finger: Finger) {
        if self.pointer_count() == 0 {
            self.gesture_fingers = 0;
        }
        self.fingers.insert(id, finger);
        self.gesture_fingers = self.gesture_fingers.max(self.pointer_count());
    }

    /// Types the waiting handle keys that `which` picks (by key), oldest first: their key-downs
    /// go out now, and they're held keys like any other from here (repeating from now).
    /// `which` gets each waiting key's touch id, key and when it went down.
    fn type_waiting(&mut self, t: f64, which: impl Fn(u32, KeyId, f64) -> bool) -> Vec<Output> {
        let mut due: Vec<(f64, u32)> = self
            .fingers
            .iter()
            .filter_map(|(&id, f)| match *f {
                Finger::Key { key, waiting: true, down_at, .. } if which(id, key, down_at) => Some((down_at, id)),
                _ => None,
            })
            .collect();
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        let held = self.modifiers();
        due.into_iter()
            .filter_map(|(_, id)| {
                let Some(Finger::Key { sent, shift, waiting, down_at, last_repeat, .. }) = self.fingers.get_mut(&id)
                else {
                    return None;
                };
                *waiting = false;
                (*down_at, *last_repeat) = (t, t);
                let (sent, shift) = (*sent, *shift);
                sent.usage().map(|u| key_msg(u, with_shift(held, shift), true))
            })
            .collect()
    }

    fn tick(&mut self, t: f64) -> Vec<Output> {
        // A hold key held alone long enough does its hold action, and types nothing. (Sym
        // switched its layer on going down: held, that's undone.)
        let held: Vec<(u32, KeyId, Action)> = self
            .fingers
            .iter()
            .filter_map(|(&id, f)| match *f {
                Finger::Key { key, waiting: true, down_at, .. } if t - down_at >= HOLD_ACTION => {
                    self.holds.action(key).map(|a| (id, key, a))
                }
                _ => None,
            })
            .collect();
        let mut out = Vec::new();
        for (id, key, action) in held {
            if key == KeyId::Sym {
                self.sym = !self.sym;
            }
            self.fingers.insert(id, Finger::Ignored);
            out.extend(self.act(action));
        }
        // A handle key held alone long enough is typed (and then repeats like any key).
        let long_waiting: Vec<KeyId> = self
            .fingers
            .values()
            .filter_map(|f| match *f {
                Finger::Key { key, waiting: true, down_at, .. } if t - down_at >= WAIT_MAX => Some(key),
                _ => None,
            })
            .collect();
        out.extend(self.type_waiting(t, |_, k, _| long_waiting.contains(&k)));
        out.extend(self.tick_held(t));
        out
    }

    /// One press of `action`, now: a key or chord goes down and up, a swipe or media key once.
    fn act(&self, action: Action) -> Vec<Output> {
        let (key, add) = match action {
            Action::Swipe(direction) => {
                return vec![Output::Send(Message::Swipe { fingers: 3, direction }), Output::Haptic];
            }
            Action::Media(key) => return vec![Output::Send(Message::Media { key }), Output::Haptic],
            Action::NextStyle => return vec![Output::NextStyle, Output::Haptic],
            Action::Key(k) => (k, Modifiers::NONE),
            Action::Chord(k, m) => (k, m),
        };
        let mods = self.modifiers() | add;
        let mut out: Vec<Output> =
            key.usage().map_or_else(Vec::new, |u| vec![key_msg(u, mods, true), key_msg(u, mods, false)]);
        out.push(Output::Haptic);
        out
    }

    fn tick_held(&mut self, t: f64) -> Vec<Output> {
        let tuning = self.tuning;
        let held = self.modifiers();
        // Held keys that are due a repeat.
        let due: Vec<(u32, u16, Modifiers)> = self
            .fingers
            .iter()
            .filter_map(|(&id, f)| match *f {
                Finger::Key { key, sent, shift, down_at, last_repeat, waiting: false, .. }
                    if !key.is_modifier()
                        && !key.is_layer_toggle()
                        && t - down_at >= tuning.repeat_delay
                        && t - last_repeat >= tuning.repeat_interval =>
                {
                    sent.usage().map(|u| (id, u, with_shift(held, shift)))
                }
                _ => None,
            })
            .collect();
        for (id, ..) in &due {
            if let Some(Finger::Key { last_repeat, .. }) = self.fingers.get_mut(id) {
                *last_repeat = t;
            }
        }
        // The space bar held still long enough: the keys become a trackpad, that finger the
        // pointer finger. (It didn't type: the space bar types when it lifts.)
        let space_held: Vec<(u32, Point)> = self
            .fingers
            .iter()
            .filter_map(|(&id, f)| match *f {
                Finger::Space { down_at, start, last } | Finger::TileKey { down_at, start, last, .. }
                    if t - down_at >= tuning.hold_to_trackpad
                        && last.distance(start) <= tuning.drag_threshold * 2.0 =>
                {
                    Some((id, last))
                }
                _ => None,
            })
            .collect();
        let became_trackpad = !space_held.is_empty();
        for (id, last) in space_held {
            self.fingers.insert(id, Finger::Pointer { last, start: last, time: t, moved: true });
            self.auto_trackpad = true;
            self.last_pointer_time = t;
        }
        // Idle: auto-trackpad goes back to keys.
        if self.auto_trackpad && !self.has_pointer_fingers() && t - self.last_pointer_time >= tuning.idle_delay {
            self.auto_trackpad = false;
        }
        // Fingers on the stick move the pointer every frame they're leaning.
        let mut stick = Vec::new();
        for f in self.fingers.values_mut() {
            if let Finger::Stick { origin, last, tick, .. } = f {
                stick.extend(stick_move(last.x - origin.x, last.y - origin.y, t - *tick, &tuning));
                *tick = t;
            }
        }
        if !stick.is_empty() {
            self.last_pointer_time = t;
        }
        let repeats = due.into_iter().map(|(_, u, m)| key_msg(u, m, true));
        repeats.chain(became_trackpad.then_some(Output::Haptic)).chain(stick.into_iter().map(Output::Send)).collect()
    }

    fn begin(&mut self, id: u32, p: Point, t: f64, zone: Zone, layers: &Layers) -> Vec<Output> {
        // With the Fingers bubble held, any other finger is a swipe of that many fingers.
        if self.fingers_bubble_held() && !matches!(zone, Zone::Bubble(_)) {
            // At 1, a drag: the click held while the finger moves, let go when it lifts.
            if self.bubble_fingers <= 1 {
                self.fingers.insert(id, Finger::ClickButton { button: MouseButton::Left, last: p });
                return vec![button_msg(MouseButton::Left, true), Output::Haptic];
            }
            self.fingers.insert(id, Finger::Swiping { start: p, last: p, done: false });
            return Vec::new();
        }
        match zone {
            Zone::Bubble(kind) => {
                self.fingers.insert(id, Finger::Bubble { kind, down_at: t, start: p, anchor: p });
                return vec![Output::Haptic];
            }
            Zone::LeftClick | Zone::RightClick => {
                let button = if zone == Zone::LeftClick { MouseButton::Left } else { MouseButton::Right };
                self.fingers.insert(id, Finger::ClickButton { button, last: p });
                return vec![button_msg(button, true), Output::Haptic];
            }
            Zone::Chrome => {
                self.fingers.insert(id, Finger::Ignored);
                return Vec::new();
            }
            // A tile's button: keys go down now and up on lift; a swipe happens at once.
            Zone::Tile(action) => {
                let (key, add) = match action {
                    Action::Swipe(direction) => {
                        self.fingers.insert(id, Finger::Ignored);
                        return vec![Output::Send(Message::Swipe { fingers: 3, direction }), Output::Haptic];
                    }
                    // One press, now: the host presses and lets go of it.
                    Action::Media(key) => {
                        self.fingers.insert(id, Finger::Ignored);
                        return vec![Output::Send(Message::Media { key }), Output::Haptic];
                    }
                    Action::NextStyle => {
                        self.fingers.insert(id, Finger::Ignored);
                        return vec![Output::NextStyle, Output::Haptic];
                    }
                    Action::Key(k) => (k, Modifiers::NONE),
                    Action::Chord(k, m) => (k, m),
                };
                let Some(usage) = key.usage() else { return Vec::new() };
                let mods = self.modifiers() | add;
                self.fingers.insert(id, Finger::TileKey { usage, mods, down_at: t, start: p, last: p });
                return vec![Output::Haptic];
            }
            Zone::Stick => {
                self.fingers.insert(id, Finger::Stick { origin: p, last: p, down_at: t, tick: t, moved: false });
                return vec![Output::Haptic];
            }
            _ => {}
        }
        if self.mode() == Mode::Trackpad {
            // On the trackpad every finger is a pointer finger, on a key or not.
            self.add_pointer(id, Finger::Pointer { last: p, start: p, time: t, moved: false });
            return Vec::new();
        }
        match zone {
            Zone::Key(KeyId::Space) => {
                self.fingers.insert(id, Finger::Space { down_at: t, start: p, last: p });
                vec![Output::Haptic]
            }
            Zone::Key(k) if k.is_layer_toggle() => {
                if k == KeyId::Sym {
                    self.sym = !self.sym;
                } else {
                    self.num = !self.num;
                }
                let finger = Finger::Key {
                    key: k,
                    sent: k,
                    shift: ShiftRule::AsHeld,
                    down_at: t,
                    last_repeat: t,
                    start: p,
                    last: p,
                    // Sym with a hold action: held alone, it does that instead (see `tick`).
                    waiting: self.holds.action(k).is_some(),
                };
                self.fingers.insert(id, finger);
                vec![Output::Haptic]
            }
            Zone::Key(k) => {
                let (sent, shift) = self.layered(k, layers);
                // Keys waiting to be typed go down first, so the order holds; a handle key's
                // partner keeps waiting with it.
                let mut out = self.type_waiting(t, |_, w, _| Some(w) != partner(k));
                // A handle key or a hold key waits (only as itself, not as a layer's symbol); with
                // swipe typing on, so does every letter, in case it starts a slide.
                let glides = self.tuning.glide && k.letter().is_some();
                let waiting = (is_handle_key(k) || self.holds.action(k).is_some() || glides) && sent == k;
                let finger =
                    Finger::Key { key: k, sent, shift, down_at: t, last_repeat: t, start: p, last: p, waiting };
                self.fingers.insert(id, finger);
                let mods = with_shift(self.modifiers(), shift);
                if !waiting {
                    out.extend(sent.usage().map(|u| key_msg(u, mods, true)));
                }
                out.push(Output::Haptic);
                out
            }
            _ => {
                self.fingers.insert(id, Finger::Pending { start: p, zone, time: t });
                Vec::new()
            }
        }
    }

    fn moved(&mut self, id: u32, p: Point, t: f64) -> Vec<Output> {
        let threshold = self.tuning.drag_threshold;
        let Some(finger) = self.fingers.get(&id).copied() else { return Vec::new() };
        match finger {
            // Sliding a finger held on the Fingers bubble up or down changes its count.
            Finger::Bubble { kind: BubbleKind::Fingers, down_at, start, anchor } => {
                let step = threshold * SCRUB_STEPS;
                let rise = anchor.y - p.y;
                if rise.abs() < step {
                    return Vec::new();
                }
                let n = i16::from(self.bubble_fingers) + if rise > 0.0 { 1 } else { -1 };
                self.bubble_fingers = n.clamp(i16::from(FEWEST_FINGERS), i16::from(MOST_FINGERS)) as u8;
                self.fingers.insert(id, Finger::Bubble { kind: BubbleKind::Fingers, down_at, start, anchor: p });
                vec![Output::Haptic]
            }
            Finger::Bubble { .. } => Vec::new(),
            Finger::Swiping { start, last, done } => {
                self.fingers.insert(id, Finger::Swiping { start, last: p, done });
                if self.bubble_fingers <= 2 {
                    // Two fingers scroll, as on the trackpad.
                    return vec![Output::Send(Message::Scroll {
                        dx: (p.x - last.x) as f32,
                        dy: (p.y - last.y) as f32,
                    })];
                }
                let (dx, dy) = (p.x - start.x, p.y - start.y);
                if done || dx.hypot(dy) < threshold * SWIPE_TRAVEL {
                    return Vec::new();
                }
                // The way the finger went, along whichever way it went furthest.
                let direction = match (dx.abs() > dy.abs(), dx > 0.0, dy > 0.0) {
                    (true, true, _) => Direction::Right,
                    (true, false, _) => Direction::Left,
                    (false, _, true) => Direction::Down,
                    (false, _, false) => Direction::Up,
                };
                self.fingers.insert(id, Finger::Swiping { start, last: p, done: true });
                vec![Output::Send(Message::Swipe { fingers: self.bubble_fingers, direction }), Output::Haptic]
            }
            Finger::Pending { start, .. } => {
                if p.distance(start) <= threshold {
                    return Vec::new();
                }
                // Off the keys and moving: the whole surface becomes a trackpad.
                self.auto_trackpad = true;
                self.add_pointer(id, Finger::Pointer { last: p, start, time: t, moved: true });
                vec![self.pointer(p.x - start.x, p.y - start.y)]
            }
            Finger::Pointer { last, start, time, moved } => {
                self.sample(t);
                let now_moved = moved || p.distance(start) > threshold;
                self.fingers.insert(id, Finger::Pointer { last: p, start, time, moved: now_moved });
                self.last_pointer_time = t;
                let (dx, dy) = (p.x - last.x, p.y - last.y);
                match (now_moved, self.pointer_count() >= 2) {
                    (false, _) => Vec::new(),
                    // Two fingers scroll; each carries half the motion.
                    (true, true) => {
                        vec![Output::Send(Message::Scroll { dx: (dx / 2.0) as f32, dy: (dy / 2.0) as f32 })]
                    }
                    (true, false) => vec![self.pointer(dx, dy)],
                }
            }
            Finger::ClickButton { button, last } => {
                // Holding a click button and moving: drag (select text, move windows).
                self.fingers.insert(id, Finger::ClickButton { button, last: p });
                self.sample(t);
                self.last_pointer_time = t;
                if !self.manual_trackpad {
                    self.auto_trackpad = true;
                }
                vec![self.pointer(p.x - last.x, p.y - last.y)]
            }
            Finger::Glide => {
                if self.glide_path.last().is_none_or(|l| l.distance(p) >= 1.0) {
                    self.glide_path.push(p);
                }
                Vec::new()
            }
            // Swipe typing: a letter not typed yet, alone, slid off well past a tap's wobble,
            // starts a slide.
            Finger::Key { key, waiting: true, start, .. }
                if self.tuning.glide
                    && key.letter().is_some()
                    && p.distance(start) > threshold * 3.0
                    && !self.fingers.iter().any(|(&o, f)| o != id && matches!(f, Finger::Key { .. })) =>
            {
                self.fingers.insert(id, Finger::Glide);
                self.glide_path = vec![start, p];
                Vec::new()
            }
            Finger::Key { key, sent, start, waiting, .. } => {
                if let Some(Finger::Key { last, .. }) = self.fingers.get_mut(&id) {
                    *last = p;
                }
                // One finger sliding on a key stays a key press. Two fingers dragging together,
                // even on keys, start the trackpad: lift both keys and make them pointer fingers.
                if p.distance(start) <= threshold * 2.0 {
                    return Vec::new();
                }
                let other = self.fingers.iter().find_map(|(&oid, f)| match *f {
                    Finger::Key { key, sent, start, last, waiting, .. }
                        if oid != id && last.distance(start) > threshold =>
                    {
                        Some((oid, key, sent, start, last, waiting))
                    }
                    _ => None,
                });
                let Some((oid, other_key, other_sent, other_start, other_last, other_waiting)) = other else {
                    return Vec::new();
                };
                // (A key still waiting was never typed, so it has nothing to let go.)
                let ups = [(key, sent, waiting), (other_key, other_sent, other_waiting)]
                    .into_iter()
                    .filter(|(k, _, w)| !k.is_layer_toggle() && !w)
                    .filter_map(|(_, s, _)| s.usage())
                    .map(|u| key_msg(u, Modifiers::NONE, false))
                    .collect();
                self.fingers.insert(id, Finger::Pointer { last: p, start, time: t, moved: true });
                self.fingers
                    .insert(oid, Finger::Pointer { last: other_last, start: other_start, time: t, moved: true });
                self.auto_trackpad = true;
                self.gesture_fingers = 2;
                self.last_pointer_time = t;
                ups
            }
            Finger::Space { down_at, start, .. } => {
                self.fingers.insert(id, Finger::Space { down_at, start, last: p });
                Vec::new()
            }
            Finger::TileKey { usage, mods, down_at, start, .. } => {
                self.fingers.insert(id, Finger::TileKey { usage, mods, down_at, start, last: p });
                Vec::new()
            }
            Finger::Stick { origin, down_at, tick, moved, .. } => {
                let moved = moved || p.distance(origin) > threshold;
                self.fingers.insert(id, Finger::Stick { origin, last: p, down_at, tick, moved });
                Vec::new()
            }
            Finger::Ignored => Vec::new(),
        }
    }

    fn end(&mut self, id: u32, t: f64, cancelled: bool, layers: &Layers) -> Vec<Output> {
        let Some(finger) = self.fingers.remove(&id) else { return Vec::new() };
        match finger {
            // A quick tap on a modifier bubble locks its keys on, or unlocks them.
            Finger::Bubble { kind: BubbleKind::Mods(m), down_at, .. }
                if !cancelled && t - down_at < self.tuning.tap_time =>
            {
                self.latched = if self.latched.contains(m) { self.latched.without(m) } else { self.latched | m };
                vec![Output::Haptic]
            }
            Finger::Bubble { .. } | Finger::Swiping { .. } => Vec::new(),
            // A slide across the letters: its track, for the app to find the word.
            Finger::Glide => {
                let path = std::mem::take(&mut self.glide_path);
                if cancelled { Vec::new() } else { vec![Output::Glide(path), Output::Haptic] }
            }
            Finger::Key { key, .. } if key.is_layer_toggle() => Vec::new(),
            // A handle key that never became a handle: typed now, down and up. One that did (its
            // touch cancelled as the drag began) was never typed.
            Finger::Key { waiting: true, .. } if cancelled => Vec::new(),
            Finger::Key { sent, shift, waiting: true, .. } => {
                let mods = with_shift(self.modifiers(), shift);
                self.shift_once = false;
                sent.usage().map_or_else(Vec::new, |u| vec![key_msg(u, mods, true), key_msg(u, mods, false)])
            }
            Finger::Key { key, sent, shift, down_at, .. } => {
                let mods = with_shift(self.modifiers(), shift);
                if key == KeyId::Shift && t - down_at < self.tuning.tap_time {
                    // A quick tap; two in a row lock (or unlock) caps. As a toggle, one tap
                    // shifts the next key.
                    match self.last_shift_tap {
                        Some(last) if t - last < self.tuning.double_tap_time => {
                            self.caps_lock = !self.caps_lock;
                            self.shift_once = false;
                            self.last_shift_tap = None;
                        }
                        _ => {
                            self.shift_once = self.tuning.shift_toggles && !self.caps_lock && !self.shift_once;
                            self.last_shift_tap = Some(t);
                        }
                    }
                } else if key.modifier().is_none() {
                    self.shift_once = false; // used up by this key
                }
                sent.usage().map_or_else(Vec::new, |u| vec![key_msg(u, mods, false)])
            }
            // A space bar that didn't turn into the trackpad: type the space now.
            Finger::Space { .. } if !cancelled => {
                let (sent, shift) = self.layered(KeyId::Space, layers);
                let mods = with_shift(self.modifiers(), shift);
                self.shift_once = false;
                sent.usage().map_or_else(Vec::new, |u| vec![key_msg(u, mods, true), key_msg(u, mods, false)])
            }
            Finger::Space { .. } => Vec::new(),
            Finger::Pending { zone, .. } => match zone {
                // A tap that just missed a key types it.
                Zone::Gap { nearest: Some(k) } if !cancelled && self.mode() == Mode::Keyboard => {
                    let (sent, shift) = self.layered(k, layers);
                    let mods = with_shift(self.modifiers(), shift);
                    sent.usage().map_or_else(Vec::new, |u| {
                        vec![key_msg(u, mods, true), key_msg(u, mods, false), Output::Haptic]
                    })
                }
                _ => Vec::new(),
            },
            Finger::Pointer { time, moved, .. } => {
                self.last_pointer_time = t;
                // A tap on the trackpad clicks; the last finger of a two-finger tap right-clicks.
                if cancelled || moved || t - time >= self.tuning.tap_time || self.pointer_count() > 0 {
                    return Vec::new();
                }
                let button = if self.gesture_fingers >= 2 { MouseButton::Right } else { MouseButton::Left };
                self.gesture_fingers = 0;
                vec![button_msg(button, true), button_msg(button, false)]
            }
            Finger::ClickButton { button, .. } => {
                self.last_pointer_time = t;
                vec![button_msg(button, false)]
            }
            // Lifted before it became the trackpad: type it now.
            Finger::TileKey { usage, mods, .. } if !cancelled => {
                vec![key_msg(usage, mods, true), key_msg(usage, mods, false)]
            }
            Finger::TileKey { .. } => Vec::new(),
            // A quick tap on the stick clicks; a lean just stops.
            Finger::Stick { down_at, moved, .. } if !cancelled && !moved && t - down_at < self.tuning.tap_time => {
                vec![button_msg(MouseButton::Left, true), button_msg(MouseButton::Left, false)]
            }
            Finger::Stick { .. } => Vec::new(),
            Finger::Ignored => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    //! Ported from Duo Keys' `DuoKeysInputTests`.
    use super::*;
    use crate::dsl::LayerTarget;

    /// Layers like the built-in boards': Sym gives punctuation, Num gives digits.
    fn layers() -> Layers {
        let sym = [(KeyId::L, LayerTarget::Char('?')), (KeyId::A, LayerTarget::Char('-'))];
        let num = [
            (KeyId::Q, LayerTarget::Char('1')),
            (KeyId::W, LayerTarget::Char('2')),
            (KeyId::Tab, LayerTarget::Key(KeyId::Esc)),
        ];
        let shift = [(KeyId::Period, LayerTarget::Char('?')), (KeyId::Slash, LayerTarget::Char('\\'))];
        Layers::from([
            (LayerName::Sym, sym.into_iter().collect()),
            (LayerName::Num, num.into_iter().collect()),
            (LayerName::Shift, shift.into_iter().collect()),
        ])
    }

    /// Runs one event, replacing `s` with the new state, and returns only the sent messages.
    fn run(s: &mut InputState, e: Event) -> Vec<Message> {
        let (next, out) = reduce(s, &e, &layers());
        *s = next;
        out.into_iter()
            .filter_map(|o| match o {
                Output::Send(m) => Some(m),
                Output::Haptic | Output::NextStyle | Output::Glide(_) => None,
            })
            .collect()
    }

    fn touch(id: u32, phase: Phase, x: f64, y: f64, time: f64, zone: Zone) -> Event {
        Event::Touch { id, phase, at: Point::new(x, y), time, zone }
    }

    fn key(usage: u16, mods: Modifiers, down: bool) -> Message {
        Message::Key { usage, mods, down }
    }

    use Phase::*;
    const SHIFT: Modifiers = Modifiers::SHIFT;
    const NONE: Modifiers = Modifiers::NONE;

    #[test]
    fn a_space_tap_types_when_it_lifts() {
        let mut s = InputState::default();
        let space = Zone::Key(KeyId::Space);
        assert!(run(&mut s, touch(1, Began, 50.0, 50.0, 0.0, space)).is_empty(), "nothing yet");
        assert!(run(&mut s, Event::Tick(0.1)).is_empty());
        assert_eq!(
            run(&mut s, touch(1, Ended, 50.0, 50.0, 0.12, space)),
            [key(0x2C, Modifiers::NONE, true), key(0x2C, Modifiers::NONE, false)]
        );
    }

    #[test]
    fn holding_the_space_bar_turns_the_keys_into_a_trackpad() {
        let mut s = InputState::default();
        let space = Zone::Key(KeyId::Space);
        run(&mut s, touch(1, Began, 50.0, 50.0, 0.0, space));
        assert!(s.pressed().contains(&KeyId::Space), "drawn pressed while held");
        assert!(run(&mut s, Event::Tick(0.6)).is_empty(), "no space, no repeat");
        assert_eq!(s.mode(), Mode::Trackpad);
        let moved = run(&mut s, touch(1, Moved, 70.0, 50.0, 0.65, space));
        assert!(matches!(moved.as_slice(), [Message::Pointer { dx, .. }] if *dx > 0.0), "{moved:?}");
        assert!(run(&mut s, touch(1, Ended, 70.0, 50.0, 0.7, space)).is_empty(), "no space, no click");
        run(&mut s, Event::Tick(2.0));
        assert_eq!(s.mode(), Mode::Keyboard, "back to keys once idle");
    }

    #[test]
    fn keys_go_down_and_up_with_modifiers_and_rollover() {
        let mut s = InputState::default();
        assert_eq!(run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::Shift))), [key(0xE1, SHIFT, true)]);
        assert_eq!(run(&mut s, touch(2, Began, 0.0, 0.0, 0.05, Zone::Key(KeyId::A))), [key(0x04, SHIFT, true)]);
        assert_eq!(run(&mut s, touch(3, Began, 0.0, 0.0, 0.06, Zone::Key(KeyId::S))), [key(0x16, SHIFT, true)]);
        assert_eq!(s.pressed(), BTreeSet::from([KeyId::Shift, KeyId::A, KeyId::S]));
        assert_eq!(run(&mut s, touch(1, Ended, 0.0, 0.0, 0.5, Zone::Key(KeyId::Shift))), [key(0xE1, NONE, false)]);
        assert_eq!(run(&mut s, touch(2, Ended, 0.0, 0.0, 0.5, Zone::Key(KeyId::A))), [key(0x04, NONE, false)]);
    }

    #[test]
    fn shift_as_a_toggle_shifts_the_next_key_only() {
        let mut s = InputState::new(Tuning { shift_toggles: true, ..Tuning::default() });
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::Shift)));
        run(&mut s, touch(1, Ended, 0.0, 0.0, 0.05, Zone::Key(KeyId::Shift)));
        assert!(s.modifiers().contains(SHIFT), "tapped: on, with no finger on it");
        // The next key comes out shifted, down and up; then Shift is off again.
        assert_eq!(run(&mut s, touch(2, Began, 0.0, 0.0, 1.0, Zone::Key(KeyId::A))), [key(0x04, SHIFT, true)]);
        assert_eq!(run(&mut s, touch(2, Ended, 0.0, 0.0, 1.05, Zone::Key(KeyId::A))), [key(0x04, SHIFT, false)]);
        assert!(!s.modifiers().contains(SHIFT));
        // Tapped twice quickly: caps lock, as before.
        for t in [2.0, 2.2] {
            run(&mut s, touch(1, Began, 0.0, 0.0, t, Zone::Key(KeyId::Shift)));
            run(&mut s, touch(1, Ended, 0.0, 0.0, t + 0.05, Zone::Key(KeyId::Shift)));
        }
        assert!(s.caps_lock && !s.shift_once);
        // Off (the default): a tap alone shifts nothing.
        let mut plain = InputState::default();
        run(&mut plain, touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::Shift)));
        run(&mut plain, touch(1, Ended, 0.0, 0.0, 0.05, Zone::Key(KeyId::Shift)));
        assert!(!plain.modifiers().contains(SHIFT));
    }

    #[test]
    fn shift_double_tap_locks_caps_and_held_keys_repeat() {
        let mut s = InputState::default();
        for t in [0.0, 0.2] {
            run(&mut s, touch(1, Began, 0.0, 0.0, t, Zone::Key(KeyId::Shift)));
            run(&mut s, touch(1, Ended, 0.0, 0.0, t + 0.05, Zone::Key(KeyId::Shift)));
        }
        assert!(s.caps_lock && s.modifiers().contains(SHIFT));
        run(&mut s, touch(2, Began, 0.0, 0.0, 1.0, Zone::Key(KeyId::J)));
        assert!(run(&mut s, Event::Tick(1.2)).is_empty());
        assert_eq!(run(&mut s, Event::Tick(1.5)), [key(0x0D, SHIFT, true)]);
    }

    #[test]
    fn drag_in_a_gap_becomes_trackpad_then_reverts_when_idle() {
        let mut s = InputState::default();
        let gap = Zone::Gap { nearest: None };
        run(&mut s, touch(1, Began, 100.0, 100.0, 0.0, gap));
        // Under the threshold: still keys.
        assert!(run(&mut s, touch(1, Moved, 104.0, 100.0, 0.02, gap)).is_empty());
        assert_eq!(s.mode(), Mode::Keyboard);
        let o = run(&mut s, touch(1, Moved, 112.0, 100.0, 0.04, gap));
        assert_eq!(s.mode(), Mode::Trackpad);
        assert!(matches!(o.first(), Some(Message::Pointer { dx, .. }) if *dx > 0.0));
        // Key taps are ignored while it's a trackpad: a touch on a key is a pointer finger.
        run(&mut s, touch(1, Ended, 112.0, 100.0, 0.1, gap));
        let tap_on_key = run(&mut s, touch(2, Began, 0.0, 0.0, 0.2, Zone::Key(KeyId::F)));
        assert!(!tap_on_key.iter().any(|m| matches!(m, Message::Key { .. })));
        run(&mut s, touch(2, Ended, 0.0, 0.0, 0.25, Zone::Key(KeyId::F)));
        // Idle past the delay (0.8 s from the last trackpad touch): back to keys.
        run(&mut s, Event::Tick(0.9));
        assert_eq!(s.mode(), Mode::Trackpad);
        run(&mut s, Event::Tick(1.1));
        assert_eq!(s.mode(), Mode::Keyboard);
    }

    #[test]
    fn manual_trackpad_stays_and_taps_click() {
        let mut s = InputState::default();
        run(&mut s, Event::ChooseMode(Mode::Trackpad));
        run(&mut s, Event::Tick(10.0));
        assert_eq!(s.mode(), Mode::Trackpad);
        // One-finger tap: left click. Two-finger tap: right click.
        run(&mut s, touch(1, Began, 0.0, 0.0, 11.0, Zone::Key(KeyId::K)));
        let left = [
            Message::Button { button: MouseButton::Left, down: true },
            Message::Button { button: MouseButton::Left, down: false },
        ];
        assert_eq!(run(&mut s, touch(1, Ended, 0.0, 0.0, 11.1, Zone::Key(KeyId::K))), left);
        run(&mut s, touch(2, Began, 0.0, 0.0, 12.0, Zone::Trackpad));
        run(&mut s, touch(3, Began, 40.0, 0.0, 12.01, Zone::Trackpad));
        assert!(run(&mut s, touch(2, Ended, 0.0, 0.0, 12.1, Zone::Trackpad)).is_empty());
        let right = [
            Message::Button { button: MouseButton::Right, down: true },
            Message::Button { button: MouseButton::Right, down: false },
        ];
        assert_eq!(run(&mut s, touch(3, Ended, 40.0, 0.0, 12.12, Zone::Trackpad)), right);
        run(&mut s, Event::ChooseMode(Mode::Keyboard));
        assert_eq!(s.mode(), Mode::Keyboard);
    }

    #[test]
    fn two_fingers_dragging_on_keys_start_the_trackpad() {
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 100.0, 100.0, 0.0, Zone::Key(KeyId::F)));
        run(&mut s, touch(2, Began, 160.0, 100.0, 0.01, Zone::Key(KeyId::J)));
        run(&mut s, touch(1, Moved, 100.0, 120.0, 0.05, Zone::Key(KeyId::F)));
        assert_eq!(s.mode(), Mode::Keyboard);
        let o = run(&mut s, touch(2, Moved, 160.0, 120.0, 0.06, Zone::Key(KeyId::J)));
        assert_eq!(s.mode(), Mode::Trackpad);
        // Both keys are let go.
        assert!(o.contains(&key(0x09, NONE, false)) && o.contains(&key(0x0D, NONE, false)));
        // One finger sliding on a key stays a key press.
        let mut k = InputState::default();
        run(&mut k, touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::A)));
        run(&mut k, touch(1, Moved, 0.0, 40.0, 0.1, Zone::Key(KeyId::A)));
        assert!(k.mode() == Mode::Keyboard && k.pressed() == BTreeSet::from([KeyId::A]));
    }

    #[test]
    fn layers_type_digits_and_shifted_punctuation() {
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::Num)));
        run(&mut s, touch(1, Ended, 0.0, 0.0, 0.05, Zone::Key(KeyId::Num)));
        assert_eq!(run(&mut s, touch(2, Began, 0.0, 0.0, 0.1, Zone::Key(KeyId::W))), [key(0x1F, NONE, true)]);
        // A key-name target: Tab is Esc on Num.
        assert_eq!(run(&mut s, touch(3, Began, 0.0, 0.0, 0.1, Zone::Key(KeyId::Tab))), [key(0x29, NONE, true)]);
        // Sym: `l` is `?`, which is Shift + `/`; Shift goes on the up too.
        let mut y = InputState::default();
        run(&mut y, touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::Sym)));
        assert_eq!(run(&mut y, touch(2, Began, 0.0, 0.0, 0.1, Zone::Key(KeyId::L))), [key(0x38, SHIFT, true)]);
        assert_eq!(run(&mut y, touch(2, Ended, 0.0, 0.0, 0.2, Zone::Key(KeyId::L))), [key(0x38, SHIFT, false)]);
    }

    #[test]
    fn shift_period_is_a_question_mark_as_on_a_phone() {
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::Shift)));
        // `?` is Shift + `/` (usage 0x38), not Shift + `.` (which would be `>`).
        assert_eq!(run(&mut s, touch(2, Began, 0.0, 0.0, 0.1, Zone::Key(KeyId::Period))), [key(0x38, SHIFT, true)]);
        let mut plain = InputState::default();
        assert_eq!(run(&mut plain, touch(2, Began, 0.0, 0.0, 0.1, Zone::Key(KeyId::Period))), [key(0x37, NONE, true)]);
    }

    #[test]
    fn shift_slash_is_a_backslash_so_both_slashes_share_a_key() {
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::Shift)));
        // `\` is its own key (usage 0x31) with Shift let go, or it would be `|`.
        assert_eq!(run(&mut s, touch(2, Began, 0.0, 0.0, 0.1, Zone::Key(KeyId::Slash))), [key(0x31, NONE, true)]);
        let mut plain = InputState::default();
        assert_eq!(run(&mut plain, touch(2, Began, 0.0, 0.0, 0.1, Zone::Key(KeyId::Slash))), [key(0x38, NONE, true)]);
    }

    #[test]
    fn handle_keys_wait_so_a_pair_held_to_resize_types_nothing() {
        let (g, h, u) = (0x0A, 0x0B, 0x18);
        let k = |key| Zone::Key(key);
        // A tap on G types it, down and up, as it lifts.
        let mut s = InputState::default();
        assert!(run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::G))).is_empty());
        assert_eq!(
            run(&mut s, touch(1, Ended, 0.0, 0.0, 0.08, k(KeyId::G))),
            [key(g, NONE, true), key(g, NONE, false)]
        );
        // Rolling from G to U keeps the order: G goes down the moment U does.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::G)));
        assert_eq!(run(&mut s, touch(2, Began, 0.0, 0.0, 0.05, k(KeyId::U))), [key(g, NONE, true), key(u, NONE, true)]);
        // "gh", rolled: H waits with G, and both type in order when G lifts first.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::G)));
        assert!(run(&mut s, touch(2, Began, 0.0, 0.0, 0.05, k(KeyId::H))).is_empty());
        let lift_g = run(&mut s, touch(1, Ended, 0.0, 0.0, 0.1, k(KeyId::G)));
        assert_eq!(lift_g, [key(g, NONE, true), key(g, NONE, false)]);
        assert_eq!(
            run(&mut s, touch(2, Ended, 0.0, 0.0, 0.15, k(KeyId::H))),
            [key(h, NONE, true), key(h, NONE, false)]
        );
        // Held together and taken as handles (their touches cancelled): nothing, ever.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::G)));
        run(&mut s, touch(2, Began, 0.0, 0.0, 0.02, k(KeyId::H)));
        assert!(run(&mut s, Event::Tick(0.41)).is_empty());
        assert!(run(&mut s, touch(1, Cancelled, 0.0, 0.0, 0.41, Zone::Chrome)).is_empty());
        assert!(run(&mut s, touch(2, Cancelled, 0.0, 0.0, 0.41, Zone::Chrome)).is_empty());
        // G held alone is typed after a moment, then repeats like any key.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::G)));
        assert_eq!(run(&mut s, Event::Tick(0.65)), [key(g, NONE, true)]);
        assert!(!run(&mut s, Event::Tick(1.2)).is_empty(), "repeats");
    }

    #[test]
    fn a_hold_key_held_alone_does_its_hold_action_and_types_nothing() {
        let (w, e, space) = (0x1A, 0x08, 0x2C);
        let k = |key| Zone::Key(key);
        let cmd = Modifiers::COMMAND;
        // A tap on W types w as it lifts; rolling into E keeps the order.
        let mut s = InputState::default();
        assert!(run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::W))).is_empty());
        assert_eq!(run(&mut s, touch(1, Ended, 0.0, 0.0, 0.1, k(KeyId::W))), [key(w, NONE, true), key(w, NONE, false)]);
        run(&mut s, touch(1, Began, 0.0, 0.0, 1.0, k(KeyId::W)));
        assert_eq!(run(&mut s, touch(2, Began, 0.0, 0.0, 1.05, k(KeyId::E))), [key(w, NONE, true), key(e, NONE, true)]);
        // Held alone: Search (Cmd+Space), once, and no w on lifting.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::W)));
        assert!(run(&mut s, Event::Tick(0.3)).is_empty(), "not yet");
        assert_eq!(run(&mut s, Event::Tick(0.5)), [key(space, cmd, true), key(space, cmd, false)]);
        assert!(run(&mut s, Event::Tick(1.5)).is_empty(), "no repeat");
        assert!(run(&mut s, touch(1, Ended, 0.0, 0.0, 1.6, k(KeyId::W))).is_empty());
        // Sym held alone: the emoji picker, and the symbol layer goes back off.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::Sym)));
        assert!(s.sym);
        let ctrl_cmd = Modifiers::CONTROL | Modifiers::COMMAND;
        assert_eq!(run(&mut s, Event::Tick(0.5)), [key(space, ctrl_cmd, true), key(space, ctrl_cmd, false)]);
        assert!(!s.sym, "holding wasn't a layer switch");
        // Sym used for a symbol first: no emoji, however long it's held after.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::Sym)));
        run(&mut s, touch(2, Began, 0.0, 0.0, 0.1, k(KeyId::A)));
        run(&mut s, touch(2, Ended, 0.0, 0.0, 0.15, k(KeyId::A)));
        assert!(run(&mut s, Event::Tick(1.0)).is_empty());
        // Q held alone: the next keyboard style, for the app; nothing goes to the computer.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::Q)));
        let (next, out) = reduce(&s, &Event::Tick(0.5), &layers());
        s = next;
        assert_eq!(out, [Output::NextStyle, Output::Haptic]);
        assert!(run(&mut s, touch(1, Ended, 0.0, 0.0, 0.6, k(KeyId::Q))).is_empty());
        // With no hold keys, W types the moment it goes down, as before.
        let mut s = InputState { holds: Holds::none(), ..InputState::default() };
        assert_eq!(run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::W))), [key(w, NONE, true)]);
    }

    #[test]
    fn a_slide_across_the_letters_hands_over_its_track_once_and_keeps_none() {
        let k = |key| Zone::Key(key);
        let mut s = InputState::new(Tuning { glide: true, ..Tuning::default() });
        // Down on H: nothing typed yet, in case it slides.
        assert!(run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, k(KeyId::H))).is_empty());
        for (i, x) in [10.0, 40.0, 80.0, 120.0].into_iter().enumerate() {
            assert!(run(&mut s, touch(1, Phase::Moved, x, 2.0, 0.01 * (i + 1) as f64, k(KeyId::H))).is_empty());
        }
        let (next, out) = reduce(&s, &touch(1, Ended, 120.0, 2.0, 0.1, k(KeyId::H)), &layers());
        s = next;
        let Some(Output::Glide(track)) = out.first() else { panic!("the slide's track: {out:?}") };
        assert_eq!(track.first(), Some(&Point::new(0.0, 0.0)));
        assert_eq!(track.last(), Some(&Point::new(120.0, 2.0)));
        // Nothing of it stays behind once handed over (privacy: nothing typed is kept).
        assert!(s.glide_path.is_empty());
        // A tap still types its letter, as it lifts.
        run(&mut s, touch(2, Began, 0.0, 0.0, 1.0, k(KeyId::A)));
        assert_eq!(
            run(&mut s, touch(2, Ended, 0.0, 0.0, 1.05, k(KeyId::A))),
            [key(0x04, NONE, true), key(0x04, NONE, false)]
        );
    }

    #[test]
    fn a_modifier_bubble_holds_its_keys_and_a_tap_locks_them() {
        use crate::bubbles::BubbleKind;
        let ctrl_alt = Modifiers::CONTROL | Modifiers::OPTION;
        let bubble = Zone::Bubble(BubbleKind::Mods(ctrl_alt));
        let backspace = 0x2A;
        // Held: Ctrl+Alt with Delete, then nothing once it's let go.
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, bubble));
        let del = run(&mut s, touch(2, Began, 0.0, 0.0, 0.5, Zone::Key(KeyId::Backspace)));
        assert_eq!(del, [key(backspace, ctrl_alt, true)]);
        run(&mut s, touch(2, Ended, 0.0, 0.0, 0.6, Zone::Key(KeyId::Backspace)));
        run(&mut s, touch(1, Ended, 0.0, 0.0, 0.7, bubble));
        assert_eq!(s.modifiers(), NONE);
        // A tap locks them on, with no holding; another tap unlocks them.
        run(&mut s, touch(1, Began, 0.0, 0.0, 1.0, bubble));
        run(&mut s, touch(1, Ended, 0.0, 0.0, 1.05, bubble));
        assert_eq!(s.modifiers(), ctrl_alt);
        run(&mut s, touch(1, Began, 0.0, 0.0, 2.0, bubble));
        run(&mut s, touch(1, Ended, 0.0, 0.0, 2.05, bubble));
        assert_eq!(s.modifiers(), NONE);
    }

    #[test]
    fn with_the_fingers_bubble_held_one_finger_swipes_as_several() {
        use crate::bubbles::BubbleKind;
        let bubble = Zone::Bubble(BubbleKind::Fingers);
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 300.0, 300.0, 0.0, bubble));
        // Another finger, even on a key, slides up: one three-finger swipe up (Mission
        // Control), once, and no key typed.
        assert!(run(&mut s, touch(2, Began, 100.0, 200.0, 0.1, Zone::Key(KeyId::F))).is_empty());
        let up = run(&mut s, touch(2, Moved, 100.0, 120.0, 0.2, Zone::Key(KeyId::F)));
        assert_eq!(up, [Message::Swipe { fingers: 3, direction: Direction::Up }]);
        assert!(run(&mut s, touch(2, Moved, 100.0, 60.0, 0.3, Zone::Key(KeyId::F))).is_empty(), "once");
        assert!(run(&mut s, touch(2, Ended, 100.0, 60.0, 0.4, Zone::Key(KeyId::F))).is_empty());
        // Sliding the held finger up on the bubble makes it four.
        let slide = s.tuning.drag_threshold * 3.5;
        run(&mut s, touch(1, Moved, 300.0, 300.0 - slide, 0.5, bubble));
        assert_eq!(s.bubble_fingers, 4);
        run(&mut s, touch(3, Began, 100.0, 200.0, 0.6, Zone::Trackpad));
        let left = run(&mut s, touch(3, Moved, 20.0, 205.0, 0.7, Zone::Trackpad));
        assert_eq!(left, [Message::Swipe { fingers: 4, direction: Direction::Left }]);
        run(&mut s, touch(3, Ended, 20.0, 205.0, 0.8, Zone::Trackpad));
        // Down to 1, it drags: the click held while the other finger moves, let go as it lifts.
        s.bubble_fingers = 1;
        let press = run(&mut s, touch(4, Began, 100.0, 200.0, 1.0, Zone::Key(KeyId::F)));
        assert_eq!(press, [Message::Button { button: MouseButton::Left, down: true }]);
        let drag = run(&mut s, touch(4, Moved, 140.0, 200.0, 1.1, Zone::Key(KeyId::F)));
        assert!(matches!(drag[..], [Message::Pointer { dx, .. }] if dx > 0.0));
        let lift = run(&mut s, touch(4, Ended, 140.0, 200.0, 1.2, Zone::Key(KeyId::F)));
        assert_eq!(lift, [Message::Button { button: MouseButton::Left, down: false }]);
    }

    #[test]
    fn a_tap_that_just_missed_types_the_nearest_key() {
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, Zone::Gap { nearest: Some(KeyId::G) }));
        let o = run(&mut s, touch(1, Ended, 0.0, 0.0, 0.05, Zone::Gap { nearest: Some(KeyId::G) }));
        assert_eq!(o, [key(0x0A, NONE, true), key(0x0A, NONE, false)]);
    }

    #[test]
    fn click_button_drag_selects() {
        let mut s = InputState::default();
        assert_eq!(
            run(&mut s, touch(1, Began, 0.0, 0.0, 0.0, Zone::LeftClick)),
            [Message::Button { button: MouseButton::Left, down: true }]
        );
        assert_eq!(run(&mut s, touch(1, Moved, 0.0, 20.0, 0.1, Zone::LeftClick)).len(), 1);
        assert_eq!(s.mode(), Mode::Trackpad);
        assert_eq!(
            run(&mut s, touch(1, Ended, 0.0, 20.0, 0.2, Zone::LeftClick)),
            [Message::Button { button: MouseButton::Left, down: false }]
        );
    }

    #[test]
    fn pointer_acceleration_is_smooth() {
        let t = Tuning::default();
        let gain = |speed: f64| match pointer_move(speed / 120.0, 0.0, 1.0 / 120.0, &t) {
            Message::Pointer { dx, .. } => f64::from(dx) / (speed / 120.0),
            _ => 0.0,
        };
        // Slow: the base speed. Faster: more, rising steadily, never jumping.
        assert!((gain(10.0) - t.pointer_gain).abs() < 0.05);
        let last = (1..=100).map(|i| f64::from(i) * 50.0).fold(gain(10.0), |last, v| {
            let g = gain(v);
            assert!(g >= last && g - last < 0.4, "jump at {v}");
            g
        });
        assert!(last <= t.pointer_gain * (1.0 + 2.5 * t.acceleration) + 1e-3);
    }

    #[test]
    fn gestures_choose_and_cycle_layers() {
        let mut s = InputState::default();
        run(&mut s, Event::ChooseLayer(Some(LayerName::Sym)));
        assert_eq!(s.layer(), Some(LayerName::Sym));
        // The test board has Sym and Num: letters -> Sym -> Num -> letters.
        let seen: Vec<_> = (0..3)
            .map(|_| {
                run(&mut s, Event::NextLayer);
                s.layer()
            })
            .collect();
        assert_eq!(seen, [Some(LayerName::Num), None, Some(LayerName::Sym)]);
        // A board with only Sym skips Num.
        let only_sym: Layers = layers().into_iter().filter(|(n, _)| *n == LayerName::Sym).collect();
        let (s2, _) = reduce(&s, &Event::NextLayer, &only_sym);
        assert_eq!(s2.layer(), None);
    }

    #[test]
    fn only_thumbs_off_the_keys_count() {
        let mut s = InputState::default();
        run(&mut s, touch(1, Began, 50.0, 300.0, 0.0, Zone::Gap { nearest: None }));
        run(&mut s, touch(2, Began, 700.0, 300.0, 0.0, Zone::Key(KeyId::K)));
        assert_eq!(s.thumbs_off_keys(400.0), Thumbs { left: true, right: false });
        run(&mut s, touch(3, Began, 800.0, 380.0, 0.1, Zone::Gap { nearest: None }));
        assert_eq!(s.thumbs_off_keys(400.0), Thumbs { left: true, right: true });
    }

    #[test]
    fn the_stick_steers_while_leaned_and_a_tap_on_it_clicks() {
        let mut s = InputState::default();
        let moved =
            |s: &mut InputState, e| run(s, e).into_iter().filter(|m| matches!(m, Message::Pointer { .. })).count();
        // Resting on it: no motion. Rolled right: the pointer goes right every frame, more
        // the further it leans, until the finger lifts.
        run(&mut s, touch(1, Phase::Began, 100.0, 100.0, 0.0, Zone::Stick));
        assert_eq!(moved(&mut s, Event::Tick(0.016)), 0);
        run(&mut s, touch(1, Phase::Moved, 106.0, 100.0, 0.02, Zone::Stick));
        let small = run(&mut s, Event::Tick(0.036));
        run(&mut s, touch(1, Phase::Moved, 116.0, 100.0, 0.04, Zone::Stick));
        let big = run(&mut s, Event::Tick(0.056));
        let dx = |m: &[Message]| match m.first() {
            Some(Message::Pointer { dx, dy }) => {
                assert_eq!(*dy, 0.0);
                *dx
            }
            other => panic!("expected motion, got {other:?}"),
        };
        assert!(dx(&small) > 0.0 && dx(&big) > dx(&small) * 2.0);
        assert!(
            run(&mut s, touch(1, Phase::Ended, 116.0, 100.0, 0.06, Zone::Stick)).is_empty(),
            "a lean doesn't click"
        );
        assert_eq!(moved(&mut s, Event::Tick(0.08)), 0);
        assert_eq!(s.mode(), Mode::Keyboard, "the stick never flips the keys into the trackpad");
        // A quick tap clicks.
        run(&mut s, touch(2, Phase::Began, 100.0, 100.0, 1.0, Zone::Stick));
        let tap = run(&mut s, touch(2, Phase::Ended, 100.0, 100.0, 1.1, Zone::Stick));
        assert_eq!(
            tap,
            vec![
                Message::Button { button: MouseButton::Left, down: true },
                Message::Button { button: MouseButton::Left, down: false }
            ]
        );
    }

    #[test]
    fn tile_buttons_press_keys_chords_and_swipes() {
        let mut s = InputState::default();
        let f5 = Zone::Tile(Action::Key(KeyId::F5));
        let usage = KeyId::F5.usage().unwrap();
        // Types when it lifts.
        assert!(run(&mut s, touch(1, Phase::Began, 10.0, 10.0, 0.0, f5)).is_empty());
        assert_eq!(
            run(&mut s, touch(1, Phase::Ended, 10.0, 10.0, 0.1, f5)),
            vec![key(usage, Modifiers::NONE, true), key(usage, Modifiers::NONE, false)]
        );
        let search = Zone::Tile(Action::Chord(KeyId::Space, Modifiers::COMMAND));
        let space = KeyId::Space.usage().unwrap();
        run(&mut s, touch(2, Phase::Began, 10.0, 10.0, 1.0, search));
        assert_eq!(
            run(&mut s, touch(2, Phase::Ended, 10.0, 10.0, 1.1, search)),
            vec![key(space, Modifiers::COMMAND, true), key(space, Modifiers::COMMAND, false)]
        );
        // Held still, it becomes the trackpad, like the space bar, and types nothing.
        run(&mut s, touch(4, Phase::Began, 10.0, 10.0, 3.0, f5));
        run(&mut s, Event::Tick(3.6));
        assert_eq!(s.mode(), Mode::Trackpad);
        assert!(!run(&mut s, touch(4, Phase::Moved, 40.0, 10.0, 3.7, f5)).is_empty(), "moves the pointer");
        let lifted = run(&mut s, touch(4, Phase::Ended, 40.0, 10.0, 3.8, f5));
        assert!(lifted.iter().all(|m| !matches!(m, Message::Key { .. })));
        let louder = Zone::Tile(Action::Media(crate::protocol::MediaKey::VolumeUp));
        assert_eq!(
            run(&mut s, touch(9, Phase::Began, 10.0, 10.0, 4.0, louder)),
            [Message::Media { key: crate::protocol::MediaKey::VolumeUp }]
        );
        assert!(run(&mut s, touch(9, Phase::Ended, 10.0, 10.0, 4.1, louder)).is_empty(), "one press, sent at once");
        let mission = Zone::Tile(Action::Swipe(crate::protocol::Direction::Up));
        assert_eq!(
            run(&mut s, touch(3, Phase::Began, 10.0, 10.0, 2.0, mission)),
            vec![Message::Swipe { fingers: 3, direction: crate::protocol::Direction::Up }]
        );
        assert!(run(&mut s, touch(3, Phase::Ended, 10.0, 10.0, 2.1, mission)).is_empty());
    }

    #[test]
    fn the_reducer_never_changes_its_input() {
        let s = InputState::default();
        let before = s.clone();
        let _ = reduce(&s, &touch(1, Began, 0.0, 0.0, 0.0, Zone::Key(KeyId::A)), &layers());
        assert_eq!(s, before);
    }
}
