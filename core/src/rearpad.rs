//! The rear trackpad: the Duo opened, its outer screen facing away, used like a PS Vita's back
//! touch pad. Index and middle fingers drive the pointer from behind while both thumbs type on
//! the front (the front keeps using [`crate::input`]).
//!
//! Like [`crate::input`], this is a reducer: [`reduce`] takes the current [`RearState`] and one
//! [`RearEvent`] and returns the new state plus the [`Message`]s to send. It never reads the
//! screen or the network, so every gesture below is tested as plain data.
//!
//! ## Gestures
//!
//! | fingers | tap                | drag                         |
//! |---------|--------------------|------------------------------|
//! | 1       | left click         | move the pointer             |
//! | 1       | tap, then tap-drag | hold the left button and drag (select text, move windows) |
//! | 2       | right click        | scroll                       |
//! | 3       | middle click       | one `Swipe` (left/right/up/down) per gesture |
//! | 4, 5    | nothing            | one `Swipe` with that many fingers           |
//! | 2 + 2, 3 + 3 (both hands) | nothing | apart from the middle, or together towards it: one [`Spread`] (stays on the phone) |
//!
//! A **tap** is every finger down and up within `tap_time`, none of them travelling past
//! `drag_threshold`. It counts the most fingers that were down at once, so a two-finger tap
//! still works when one finger lifts a moment before the other.
//!
//! A **swipe** fires once, as soon as the fingers' average travel passes `swipe_distance`,
//! in whichever direction it went furthest. The gesture is then spent until every finger lifts,
//! so a long swipe never fires twice. What a swipe *does* is the host's choice (see
//! `docs/REAR_TRACKPAD.md`): the phone only says "three fingers, left".
//!
//! A **spread** is both hands at once: two (or three) fingers of each hand on its own half of
//! the back, moving apart towards their edges ([`Way::Out`]) or together towards the middle
//! ([`Way::In`], a pinch). It fires once, when each hand has travelled half of
//! `swipe_distance`, and reports which way, how many fingers each hand used, plus which
//! thumbs were held on the front ([`Thumbs`], told by the app with [`RearEvent::Thumbs`]).
//! Unlike a swipe it never goes to the host: [`crate::gestures`] turns it into whatever the
//! person set up (switch to symbols, press a hotkey, ...). Four fingers all moving one way are
//! still a four-finger swipe.
//!
//! ## Holding the device
//!
//! The back is where your fingers rest to hold the phone, so two rules keep a grip from turning
//! into input:
//!
//! - **Grip margin.** Only touches that *start* inside `RearConfig::area` count. The app sets
//!   it to the back screen inset by a few millimetres; a finger landing on the rim is ignored
//!   until it lifts.
//! - **Resting fingers.** A finger that stays put for `rest_time` while nothing has been decided
//!   becomes *resting*: it no longer counts toward the finger total, moves nothing and clicks
//!   nothing. If it later travels past `drag_threshold` it wakes and joins in again.
//!
//! ## Mirroring
//!
//! Seen from the front, the back screen is mirrored: a finger moving to *your* right moves
//! towards the back screen's left edge. `mirror_x` / `mirror_y` flip the motion so the pointer
//! follows your hand. Which of them a given device needs is **unconfirmed** until measured on
//! the device (it depends on how the back screen's coordinates turn with the hinge).
//! `upside_down` turns everything half a circle for people who hold the device the other way
//! up. Spreads and pinches need no flip: turning swaps the hands *and* their directions.

use crate::geometry::{Point, Rect, Size};
use crate::input::{Phase, Tuning, pointer_move};
use crate::protocol::{Direction, Message, MouseButton};
use std::collections::{BTreeMap, BTreeSet};

/// Everything the app chooses about the rear trackpad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RearConfig {
    /// Pointer speed, acceleration, tap and double-tap times, drag threshold: shared with the
    /// front trackpad, so both feel the same.
    pub tuning: Tuning,
    /// Where on the back screen a touch must start to count (back-screen points).
    pub area: Rect,
    /// Flip horizontal / vertical motion (see "Mirroring" above).
    pub mirror_x: bool,
    pub mirror_y: bool,
    /// The device is held upside down (turned half a circle): flips both directions on top of
    /// the mirroring. Many people hold the open device this way round.
    pub upside_down: bool,
    /// Seconds a finger may sit still, with nothing decided, before it counts as resting.
    pub rest_time: f64,
    /// Average travel, points, that turns three or more fingers into a swipe.
    pub swipe_distance: f64,
}

impl RearConfig {
    /// The defaults for a back screen of `size` points: the whole screen minus a `grip`
    /// margin (points) on every side, mirrored left-to-right.
    pub fn for_screen(size: Size, grip: f64, tuning: Tuning) -> RearConfig {
        RearConfig {
            tuning,
            area: Rect::from_size(size).inset(grip, grip),
            mirror_x: true,
            mirror_y: false,
            upside_down: false,
            rest_time: 0.5,
            swipe_distance: 40.0,
        }
    }
}

/// Which thumbs are held down on the front while the back gestures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Thumbs {
    pub left: bool,
    pub right: bool,
}

/// Which way a two-handed spread went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Way {
    /// Hands apart, from the middle out towards the edges.
    Out,
    /// Hands together, from the edges in towards the middle (a pinch).
    In,
}

/// A two-handed spread (see the module notes): which way, fingers per hand, and the thumbs held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Spread {
    pub way: Way,
    /// 2 or 3.
    pub per_hand: u8,
    pub thumbs: Thumbs,
}

/// What the rear trackpad is told: a touch on the back screen (back-screen points, time in
/// seconds), a once-a-frame tick so still fingers can become resting, or which thumbs are now
/// held on the front (the app sends this whenever that changes).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RearEvent {
    Touch { id: u32, phase: Phase, at: Point, time: f64 },
    Tick(f64),
    Thumbs(Thumbs),
}

/// What the app does as a result: send a message to the host, or act on a spread on the phone.
#[derive(Debug, Clone, PartialEq)]
pub enum RearOutput {
    Send(Message),
    Spread(Spread),
}

/// One finger on the back.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Finger {
    /// Where it landed (or woke up), to measure its travel.
    start: Point,
    /// Where it was last seen.
    last: Point,
    /// When it landed (or woke up).
    down_at: f64,
    /// Holding the device, not gesturing (see "Resting fingers").
    resting: bool,
}

/// What the current gesture has turned out to be.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    /// Fingers are down but none has moved far: could still be a tap.
    Undecided,
    /// One finger moving the pointer.
    Pointing,
    /// Tap-and-drag: the left button is held while one finger moves.
    Dragging,
    /// Two fingers scrolling.
    Scrolling,
    /// Three or more fingers travelling; `travel` is their average travel so far.
    Swiping { fingers: u8, travel: (f64, f64) },
    /// The gesture fired (a swipe); nothing more until every finger lifts.
    Spent,
}

/// Everything the rear trackpad remembers between events.
#[derive(Debug, Clone, PartialEq)]
pub struct RearState {
    pub config: RearConfig,
    /// Fingers that count (active or resting), by touch id.
    fingers: BTreeMap<u32, Finger>,
    /// Touches that started in the grip margin: ignored until they lift.
    gripping: BTreeSet<u32>,
    act: Act,
    /// When the current gesture's first finger landed.
    began: f64,
    /// The most active fingers down at once in this gesture (decides which button a tap is).
    most: usize,
    /// Something was decided this gesture, so lifting is not a tap.
    decided: bool,
    /// When the last one-finger tap lifted, for tap-and-drag.
    last_tap: Option<f64>,
    /// This gesture began soon after a one-finger tap: moving it drags.
    drag_armed: bool,
    /// Seconds between the last two motion samples (finger speed, for acceleration).
    sample_gap: f64,
    last_sample: Option<f64>,
    /// Thumbs held on the front right now.
    thumbs: Thumbs,
}

impl RearState {
    pub fn new(config: RearConfig) -> RearState {
        RearState {
            config,
            fingers: BTreeMap::new(),
            gripping: BTreeSet::new(),
            act: Act::Undecided,
            began: 0.0,
            most: 0,
            decided: false,
            last_tap: None,
            drag_armed: false,
            sample_gap: 1.0 / 60.0,
            last_sample: None,
            thumbs: Thumbs::default(),
        }
    }

    /// Fingers gesturing right now (not resting, not gripping). For drawing a hint on screen.
    pub fn active_fingers(&self) -> usize {
        self.fingers.values().filter(|f| !f.resting).count()
    }

    /// Whether the left button is held by a tap-and-drag. For drawing a hint on screen.
    pub fn dragging(&self) -> bool {
        self.act == Act::Dragging
    }
}

/// The reducer. Returns the next state and the messages to send; `state` is never changed.
///
/// As in [`crate::input::reduce`], it copies the state and small `&mut self` helpers update the
/// copy: the mutation never escapes this call.
pub fn reduce(state: &RearState, event: &RearEvent) -> (RearState, Vec<RearOutput>) {
    let mut s = state.clone();
    let out = match *event {
        RearEvent::Tick(t) => {
            s.settle(t);
            Vec::new()
        }
        RearEvent::Thumbs(thumbs) => {
            s.thumbs = thumbs;
            Vec::new()
        }
        RearEvent::Touch { id, phase, at, time } => {
            s.settle(time);
            match phase {
                Phase::Began => s.begin(id, at, time),
                Phase::Moved => s.moved(id, at, time),
                Phase::Ended => s.end(id, time, false),
                Phase::Cancelled => s.end(id, time, true),
            }
        }
    };
    (s, out)
}

/// The way a travel of (dx, dy) went furthest.
fn direction(dx: f64, dy: f64) -> Direction {
    match (dx.abs() >= dy.abs(), dx >= 0.0, dy >= 0.0) {
        (true, true, _) => Direction::Right,
        (true, false, _) => Direction::Left,
        (false, _, true) => Direction::Down,
        (false, _, false) => Direction::Up,
    }
}

/// The button a tap with `fingers` fingers clicks, if any.
fn tap_button(fingers: usize) -> Option<MouseButton> {
    match fingers {
        1 => Some(MouseButton::Left),
        2 => Some(MouseButton::Right),
        3 => Some(MouseButton::Middle),
        _ => None,
    }
}

fn click(button: MouseButton) -> Vec<RearOutput> {
    [true, false].map(|down| RearOutput::Send(Message::Button { button, down })).to_vec()
}

fn send(m: Message) -> Vec<RearOutput> {
    vec![RearOutput::Send(m)]
}

impl RearState {
    /// Fingers that have sat still long enough, while nothing is decided, start resting.
    fn settle(&mut self, t: f64) {
        if self.act != Act::Undecided {
            return;
        }
        let (rest, threshold) = (self.config.rest_time, self.config.tuning.drag_threshold);
        for f in self.fingers.values_mut() {
            if !f.resting && t - f.down_at >= rest && f.start.distance(f.last) < threshold {
                f.resting = true;
            }
        }
    }

    /// A gesture changed shape (a finger landed, lifted or woke): pointing and scrolling start
    /// over with the fingers now down, measuring travel from where they are now. Dragging,
    /// swiping and spent gestures carry on.
    fn rethink(&mut self, t: f64) {
        if matches!(self.act, Act::Pointing | Act::Scrolling) {
            self.act = Act::Undecided;
            for f in self.fingers.values_mut().filter(|f| !f.resting) {
                *f = Finger { start: f.last, down_at: t, ..*f };
            }
        }
    }

    /// A finger landed: a new gesture if no other finger is gesturing, otherwise it joins in.
    fn begin(&mut self, id: u32, p: Point, t: f64) -> Vec<RearOutput> {
        if !self.config.area.contains(p) {
            self.gripping.insert(id);
            return Vec::new();
        }
        if self.active_fingers() == 0 {
            self.act = Act::Undecided;
            self.began = t;
            self.most = 0;
            self.decided = false;
            self.drag_armed = self.last_tap.is_some_and(|tap| t - tap <= self.config.tuning.double_tap_time);
            self.last_sample = None;
        } else {
            self.rethink(t);
        }
        self.fingers.insert(id, Finger { start: p, last: p, down_at: t, resting: false });
        self.most = self.most.max(self.active_fingers());
        Vec::new()
    }

    /// The motion of (dx, dy) as the person sees it from the front.
    fn mirrored(&self, dx: f64, dy: f64) -> (f64, f64) {
        let flip = |v: f64, on: bool| if on { -v } else { v };
        let c = &self.config;
        (flip(dx, c.mirror_x != c.upside_down), flip(dy, c.mirror_y != c.upside_down))
    }

    fn moved(&mut self, id: u32, p: Point, t: f64) -> Vec<RearOutput> {
        let Some(&finger) = self.fingers.get(&id) else { return Vec::new() };
        let threshold = self.config.tuning.drag_threshold;

        // A resting finger only wakes once it travels; until then it moves nothing.
        if finger.resting {
            if finger.start.distance(p) >= threshold {
                self.fingers.insert(id, Finger { start: p, last: p, down_at: t, resting: false });
                self.decided = true; // a finger that rested first was never a tap
                self.rethink(t);
                self.most = self.most.max(self.active_fingers());
            }
            return Vec::new();
        }

        self.fingers.insert(id, Finger { last: p, ..finger });
        // Each finger contributes its share of the fingers' average (centroid) motion.
        let n = self.active_fingers().max(1) as f64;
        let (dx, dy) = self.mirrored((p.x - finger.last.x) / n, (p.y - finger.last.y) / n);
        // How long since the last sample, for the pointer's acceleration.
        self.sample_gap = self.last_sample.map_or(self.sample_gap, |last| t - last);
        self.last_sample = Some(t);

        match self.act {
            Act::Undecided if finger.start.distance(p) >= threshold => {
                self.decided = true;
                let fingers = self.active_fingers();
                self.act = match fingers {
                    1 if self.drag_armed => Act::Dragging,
                    1 => Act::Pointing,
                    2 => Act::Scrolling,
                    _ => {
                        // Start from the travel so far, so a quick flick still crosses the line.
                        Act::Swiping { fingers: fingers as u8, travel: self.centroid_travel() }
                    }
                };
                match self.act {
                    Act::Dragging => send(Message::Button { button: MouseButton::Left, down: true }),
                    Act::Swiping { .. } => self.swipe_step(0.0, 0.0),
                    _ => Vec::new(),
                }
            }
            Act::Undecided | Act::Spent => Vec::new(),
            Act::Pointing | Act::Dragging => send(pointer_move(dx, dy, self.sample_gap, &self.config.tuning)),
            // The sum of both fingers' halves is the centroid's motion: content follows it.
            Act::Scrolling => send(Message::Scroll { dx: dx as f32, dy: dy as f32 }),
            Act::Swiping { .. } => self.swipe_step(dx, dy),
        }
    }

    /// A spread, if the fingers are two hands moving apart or together: the same number (2 or
    /// 3) on each half of the back, each hand's average sideways travel at least half
    /// `swipe_distance`, the hands going opposite ways. Measured on the back screen's own
    /// coordinates: mirroring swaps the hands *and* their directions, so "apart" and
    /// "together" mean the same either way.
    fn spread(&self) -> Option<Spread> {
        let middle = self.config.area.mid_x();
        let active = || self.fingers.values().filter(|f| !f.resting);
        let (left, right): (Vec<&Finger>, Vec<&Finger>) = active().partition(|f| f.start.x < middle);
        let mean_dx = |hand: &[&Finger]| hand.iter().map(|f| f.last.x - f.start.x).sum::<f64>() / hand.len() as f64;
        let reach = self.config.swipe_distance / 2.0;
        let per_hand = left.len();
        if per_hand != right.len() || !(2..=3).contains(&per_hand) {
            return None;
        }
        let way = match (mean_dx(&left), mean_dx(&right)) {
            (l, r) if l <= -reach && r >= reach => Way::Out,
            (l, r) if l >= reach && r <= -reach => Way::In,
            _ => return None,
        };
        Some(Spread { way, per_hand: per_hand as u8, thumbs: self.thumbs })
    }

    /// How far the gesturing fingers' average position has moved since they landed, as seen
    /// from the front.
    fn centroid_travel(&self) -> (f64, f64) {
        let active: Vec<&Finger> = self.fingers.values().filter(|f| !f.resting).collect();
        let n = active.len().max(1) as f64;
        let (sx, sy) = active.iter().fold((0.0, 0.0), |(x, y), f| (x + f.last.x - f.start.x, y + f.last.y - f.start.y));
        self.mirrored(sx / n, sy / n)
    }

    /// Adds (dx, dy) to a swipe's travel, and fires it (or a spread) once it's far enough.
    fn swipe_step(&mut self, dx: f64, dy: f64) -> Vec<RearOutput> {
        let Act::Swiping { fingers, travel } = self.act else { return Vec::new() };
        let travel = (travel.0 + dx, travel.1 + dy);
        if let Some(spread) = self.spread() {
            self.act = Act::Spent;
            vec![RearOutput::Spread(spread)]
        } else if travel.0.hypot(travel.1) >= self.config.swipe_distance {
            self.act = Act::Spent;
            send(Message::Swipe { fingers, direction: direction(travel.0, travel.1) })
        } else {
            self.act = Act::Swiping { fingers, travel };
            Vec::new()
        }
    }

    fn end(&mut self, id: u32, t: f64, cancelled: bool) -> Vec<RearOutput> {
        if self.gripping.remove(&id) {
            return Vec::new();
        }
        let Some(finger) = self.fingers.remove(&id) else { return Vec::new() };
        if finger.resting {
            return Vec::new();
        }
        if self.active_fingers() > 0 {
            // Others are still down: a tap waits for the last finger; anything else starts over
            // with the fingers that are left (and can no longer be a tap).
            if self.act != Act::Undecided {
                self.decided = true;
            }
            self.rethink(t);
            return Vec::new();
        }

        // The last gesturing finger lifted: the gesture is over.
        let out = match self.act {
            Act::Dragging => send(Message::Button { button: MouseButton::Left, down: false }),
            Act::Undecided if !self.decided && !cancelled && t - self.began <= self.config.tuning.tap_time => {
                tap_button(self.most).map(click).unwrap_or_default()
            }
            _ => Vec::new(),
        };
        // Only a plain one-finger tap arms tap-and-drag.
        let was_tap = !out.is_empty() && self.act == Act::Undecided && self.most == 1;
        self.last_tap = was_tap.then_some(t);
        self.act = Act::Undecided;
        self.decided = false;
        self.drag_armed = false;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 400 x 300 pt back screen with a 10 pt grip margin; mirroring off unless a test turns it
    /// on, so the numbers read naturally.
    fn pad() -> RearState {
        let config =
            RearConfig { mirror_x: false, ..RearConfig::for_screen(Size::new(400.0, 300.0), 10.0, Tuning::default()) };
        RearState::new(config)
    }

    fn touch(id: u32, phase: Phase, x: f64, y: f64, time: f64) -> RearEvent {
        RearEvent::Touch { id, phase, at: Point::new(x, y), time }
    }

    /// Runs a script of events, returning the final state and everything that came out.
    fn run_all(s: RearState, events: &[RearEvent]) -> (RearState, Vec<RearOutput>) {
        events.iter().fold((s, Vec::new()), |(s, mut out), e| {
            let (next, more) = reduce(&s, e);
            out.extend(more);
            (next, out)
        })
    }

    /// The same, keeping only what was sent to the host (and checking nothing else came out).
    fn run(s: RearState, events: &[RearEvent]) -> (RearState, Vec<Message>) {
        let (s, out) = run_all(s, events);
        let sent = out
            .into_iter()
            .map(|o| match o {
                RearOutput::Send(m) => m,
                other => panic!("expected only messages, got {other:?}"),
            })
            .collect();
        (s, sent)
    }

    fn clicks(button: MouseButton) -> Vec<Message> {
        [true, false].map(|down| Message::Button { button, down }).to_vec()
    }

    /// `fingers` fingers land together at x = 100, 140, 180 ..., all at y = 150.
    fn land(fingers: u32, time: f64) -> Vec<RearEvent> {
        (0..fingers).map(|i| touch(i, Phase::Began, 100.0 + 40.0 * i as f64, 150.0, time)).collect()
    }

    fn lift(fingers: u32, time: f64) -> Vec<RearEvent> {
        (0..fingers).map(|i| touch(i, Phase::Ended, 100.0 + 40.0 * i as f64, 150.0, time)).collect()
    }

    /// All `fingers` fingers move together by (dx, dy) in `steps` steps, starting at `time`.
    fn slide(fingers: u32, dx: f64, dy: f64, steps: u32, time: f64) -> Vec<RearEvent> {
        (1..=steps)
            .flat_map(|k| {
                let f = k as f64 / steps as f64;
                (0..fingers).map(move |i| {
                    touch(i, Phase::Moved, 100.0 + 40.0 * i as f64 + dx * f, 150.0 + dy * f, time + 0.016 * k as f64)
                })
            })
            .collect()
    }

    #[test]
    fn taps_click_by_finger_count() {
        for (fingers, button) in [(1, MouseButton::Left), (2, MouseButton::Right), (3, MouseButton::Middle)] {
            let (_, sent) = run(pad(), &[land(fingers, 1.0), lift(fingers, 1.1)].concat());
            assert_eq!(sent, clicks(button), "{fingers}-finger tap");
        }
        // Four fingers tapping do nothing.
        assert!(run(pad(), &[land(4, 1.0), lift(4, 1.1)].concat()).1.is_empty());
    }

    #[test]
    fn a_two_finger_tap_survives_a_staggered_lift() {
        let script = [
            land(2, 1.0),
            vec![touch(0, Phase::Ended, 100.0, 150.0, 1.08)],
            vec![touch(1, Phase::Ended, 140.0, 150.0, 1.15)],
        ]
        .concat();
        assert_eq!(run(pad(), &script).1, clicks(MouseButton::Right));
    }

    #[test]
    fn a_slow_or_cancelled_touch_is_not_a_tap() {
        assert!(run(pad(), &[land(1, 1.0), lift(1, 1.4)].concat()).1.is_empty());
        let cancelled = [land(1, 1.0), vec![touch(0, Phase::Cancelled, 100.0, 150.0, 1.1)]].concat();
        assert!(run(pad(), &cancelled).1.is_empty());
    }

    #[test]
    fn one_finger_moves_the_pointer_and_does_not_click() {
        let (_, sent) = run(pad(), &[land(1, 1.0), slide(1, 30.0, 0.0, 5, 1.0), lift(1, 1.2)].concat());
        assert!(!sent.is_empty());
        assert!(sent.iter().all(|m| matches!(m, Message::Pointer { dx, .. } if *dx > 0.0)), "{sent:?}");
    }

    #[test]
    fn mirroring_flips_the_pointer() {
        let mirrored = RearState::new(RearConfig { mirror_x: true, ..pad().config });
        let (_, sent) = run(mirrored, &[land(1, 1.0), slide(1, 30.0, 10.0, 5, 1.0)].concat());
        assert!(sent.iter().all(|m| matches!(m, Message::Pointer { dx, dy } if *dx < 0.0 && *dy > 0.0)), "{sent:?}");
    }

    #[test]
    fn upside_down_turns_motion_half_a_circle_but_not_spreads() {
        let flipped = RearState::new(RearConfig { upside_down: true, ..pad().config });
        let (_, sent) = run(flipped.clone(), &[land(1, 1.0), slide(1, 30.0, 10.0, 5, 1.0)].concat());
        assert!(sent.iter().all(|m| matches!(m, Message::Pointer { dx, dy } if *dx < 0.0 && *dy < 0.0)), "{sent:?}");
        let (_, out) = run_all(flipped, &spread_script(2, -30.0, 1.0));
        assert_eq!(out, vec![RearOutput::Spread(Spread { way: Way::In, per_hand: 2, thumbs: Thumbs::default() })]);
    }

    #[test]
    fn two_fingers_scroll() {
        let (_, sent) = run(pad(), &[land(2, 1.0), slide(2, 0.0, -60.0, 6, 1.0), lift(2, 1.2)].concat());
        assert!(sent.iter().all(|m| matches!(m, Message::Scroll { dx, dy } if *dx == 0.0 && *dy < 0.0)), "{sent:?}");
        // The content scrolls about as far as the fingers' centroid travelled (minus the
        // threshold spent deciding).
        let total: f32 = sent.iter().map(|m| if let Message::Scroll { dy, .. } = m { *dy } else { 0.0 }).sum();
        assert!((-60.0..=-40.0).contains(&total), "scrolled {total}");
    }

    #[test]
    fn three_and_four_finger_swipes_fire_once_each_way() {
        let cases = [
            (3, -80.0, 0.0, Direction::Left),
            (3, 80.0, 0.0, Direction::Right),
            (3, 0.0, -80.0, Direction::Up),
            (3, 5.0, 80.0, Direction::Down),
            (4, 80.0, -10.0, Direction::Right),
        ];
        for (fingers, dx, dy, direction) in cases {
            let script = [land(fingers, 1.0), slide(fingers, dx, dy, 10, 1.0), lift(fingers, 1.3)].concat();
            let (_, sent) = run(pad(), &script);
            assert_eq!(sent, vec![Message::Swipe { fingers: fingers as u8, direction }], "{fingers} {direction:?}");
        }
    }

    #[test]
    fn a_short_three_finger_drag_does_nothing() {
        let script = [land(3, 1.0), slide(3, 20.0, 0.0, 4, 1.0), lift(3, 1.2)].concat();
        assert!(run(pad(), &script).1.is_empty());
    }

    #[test]
    fn tap_then_drag_holds_the_left_button() {
        let script = [
            land(1, 1.0),
            lift(1, 1.08),
            land(1, 1.2), // within the double-tap time
            slide(1, 40.0, 0.0, 4, 1.2),
            lift(1, 1.4),
        ]
        .concat();
        let (end, sent) = run(pad(), &script);
        let down = Message::Button { button: MouseButton::Left, down: true };
        let up = Message::Button { button: MouseButton::Left, down: false };
        assert_eq!(sent[..2], clicks(MouseButton::Left)[..]);
        assert_eq!(sent[2], down);
        assert!(sent[3..sent.len() - 1].iter().all(|m| matches!(m, Message::Pointer { .. })));
        assert_eq!(sent.last(), Some(&up));
        assert!(!end.dragging());
        // Too long after the tap: just pointing.
        let late = [land(1, 1.0), lift(1, 1.08), land(1, 2.0), slide(1, 40.0, 0.0, 4, 2.0)].concat();
        let sent = run(pad(), &late).1;
        assert_eq!(sent[..2], clicks(MouseButton::Left)[..]);
        assert!(sent[2..].iter().all(|m| matches!(m, Message::Pointer { .. })), "{sent:?}");
    }

    #[test]
    fn touches_on_the_grip_margin_are_ignored() {
        let script = [
            touch(7, Phase::Began, 4.0, 150.0, 1.0),
            touch(7, Phase::Moved, 60.0, 150.0, 1.05),
            touch(7, Phase::Ended, 60.0, 150.0, 1.1),
        ];
        assert!(run(pad(), &script).1.is_empty());
    }

    #[test]
    fn a_resting_finger_neither_counts_nor_clicks() {
        // Finger 9 holds the device; finger 0 taps while it rests: a left click, not a right one.
        let script = [
            vec![touch(9, Phase::Began, 300.0, 200.0, 0.0), RearEvent::Tick(0.6)],
            land(1, 1.0),
            lift(1, 1.1),
            vec![touch(9, Phase::Ended, 300.0, 200.0, 2.0)],
        ]
        .concat();
        let (end, sent) = run(pad(), &script);
        assert_eq!(sent, clicks(MouseButton::Left));
        assert_eq!(end.active_fingers(), 0);
    }

    #[test]
    fn a_resting_finger_wakes_when_it_moves() {
        let script = [
            touch(0, Phase::Began, 100.0, 150.0, 0.0),
            RearEvent::Tick(0.6),
            touch(0, Phase::Moved, 103.0, 150.0, 0.7), // a twitch: still resting
            touch(0, Phase::Moved, 120.0, 150.0, 0.8), // wakes here
            touch(0, Phase::Moved, 130.0, 150.0, 0.82),
            touch(0, Phase::Moved, 140.0, 150.0, 0.84),
        ];
        let (_, sent) = run(pad(), &script);
        assert!(!sent.is_empty() && sent.iter().all(|m| matches!(m, Message::Pointer { .. })), "{sent:?}");
    }

    #[test]
    fn a_second_finger_turns_pointing_into_scrolling() {
        let script = [
            land(1, 1.0),
            slide(1, 30.0, 0.0, 3, 1.0),
            vec![touch(1, Phase::Began, 170.0, 150.0, 1.1)],
            vec![
                touch(0, Phase::Moved, 130.0, 170.0, 1.12),
                touch(1, Phase::Moved, 170.0, 170.0, 1.12),
                touch(0, Phase::Moved, 130.0, 190.0, 1.14),
                touch(1, Phase::Moved, 170.0, 190.0, 1.14),
            ],
        ]
        .concat();
        let (_, sent) = run(pad(), &script);
        assert!(matches!(sent.last(), Some(Message::Scroll { .. })), "{sent:?}");
        assert!(!sent.iter().any(|m| matches!(m, Message::Button { .. })));
    }

    /// Both hands: `per_hand` fingers each, left hand near x = 160, right near x = 240 (the
    /// middle of the 400-wide pad is 200), moving `reach` points apart (negative: together).
    fn spread_script(per_hand: u32, reach: f64, time: f64) -> Vec<RearEvent> {
        let xs: Vec<(u32, f64, f64)> = (0..per_hand).flat_map(|i| [(i, 160.0, -1.0), (10 + i, 240.0, 1.0)]).collect();
        let y = |id: u32| 100.0 + 30.0 * (id % 10) as f64;
        let land = xs.iter().map(|&(id, x, _)| touch(id, Phase::Began, x, y(id), time));
        let moves = (1..=8).flat_map(|k| {
            let xs = xs.clone();
            xs.into_iter().map(move |(id, x, way)| {
                touch(id, Phase::Moved, x + way * reach * k as f64 / 8.0, y(id), time + 0.016 * k as f64)
            })
        });
        let lift = xs.iter().map(|&(id, x, way)| touch(id, Phase::Ended, x + way * reach, y(id), time + 0.3));
        land.chain(moves).chain(lift).collect()
    }

    #[test]
    fn both_hands_spreading_out_is_a_spread_not_a_swipe() {
        for per_hand in [2, 3] {
            let (_, out) = run_all(pad(), &spread_script(per_hand, 60.0, 1.0));
            let want = Spread { way: Way::Out, per_hand: per_hand as u8, thumbs: Thumbs::default() };
            assert_eq!(out, vec![RearOutput::Spread(want)], "{per_hand} per hand");
        }
    }

    #[test]
    fn both_hands_pinching_in_is_an_inward_spread() {
        for per_hand in [2, 3] {
            let (_, out) = run_all(pad(), &spread_script(per_hand, -30.0, 1.0));
            let want = Spread { way: Way::In, per_hand: per_hand as u8, thumbs: Thumbs::default() };
            assert_eq!(out, vec![RearOutput::Spread(want)], "{per_hand} per hand");
        }
    }

    #[test]
    fn a_spread_carries_the_thumbs_held_on_the_front() {
        let both = Thumbs { left: true, right: true };
        let script = [vec![RearEvent::Thumbs(both)], spread_script(2, 60.0, 1.0)].concat();
        assert_eq!(
            run_all(pad(), &script).1,
            vec![RearOutput::Spread(Spread { way: Way::Out, per_hand: 2, thumbs: both })]
        );
        // Thumbs lifted again before the next spread: none reported.
        let script = [script, vec![RearEvent::Thumbs(Thumbs::default())], spread_script(2, 60.0, 3.0)].concat();
        let out = run_all(pad(), &script).1;
        assert_eq!(out[1], RearOutput::Spread(Spread { way: Way::Out, per_hand: 2, thumbs: Thumbs::default() }));
    }

    #[test]
    fn four_fingers_one_way_or_a_short_spread_are_not_spreads() {
        // 2 + 2 moving the same way: a plain four-finger swipe.
        let same_way: Vec<RearEvent> = spread_script(2, 60.0, 1.0)
            .into_iter()
            .map(|e| match e {
                RearEvent::Touch { id, phase, at, time } if id >= 10 => {
                    // Mirror the right hand's motion so it also goes left.
                    let x = 240.0 - (at.x - 240.0);
                    RearEvent::Touch { id, phase, at: Point::new(x, at.y), time }
                }
                other => other,
            })
            .collect();
        let (_, sent) = run(pad(), &same_way);
        assert_eq!(sent, vec![Message::Swipe { fingers: 4, direction: Direction::Left }]);
        // Hands moving apart, but not far enough: nothing.
        assert!(run_all(pad(), &spread_script(2, 15.0, 1.0)).1.is_empty());
    }

    #[test]
    fn the_reducer_never_changes_its_input() {
        let s = pad();
        let before = s.clone();
        let _ = reduce(&s, &touch(0, Phase::Began, 100.0, 100.0, 0.0));
        assert_eq!(s, before);
    }
}
