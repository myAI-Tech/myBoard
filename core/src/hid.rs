//! The phone as an ordinary Bluetooth keyboard and mouse: events in, HID reports out.
//!
//! In Bluetooth mode there is no myBoard on the computer. The phone pairs with it like any
//! Bluetooth keyboard, and the computer's own driver reads **HID reports**: small fixed-size
//! packets, the same ones a USB keyboard sends. This module makes them from the same
//! [`Message`]s the Mac host gets. It is pure, and nothing in it is about iOS: an Android app
//! can hand the same reports to Android's `BluetoothHidDevice`.
//!
//! | report | id | bytes |
//! |---|---|---|
//! | keyboard | 1 | modifiers, 0, then up to six keys held |
//! | mouse | 2 | buttons, x (i16), y (i16), wheel (i8), sideways wheel (i8) |
//! | media | 3 | one media key (u16), or 0 |
//!
//! [`REPORT_MAP`] describes these to the computer. Computers remember it from pairing, so
//! after changing it, the phone has to be forgotten and paired again.
//!
//! ## Why reports wait in a queue
//!
//! Bluetooth is slower than a finger: a phone link carries a few dozen reports a second. Sending
//! every pointer move would fill the phone's send buffer, and the pointer would trail behind the
//! finger. So [`Hid`] keeps what hasn't gone yet. Moves that are still waiting are added
//! together, keys and clicks always go through in order, and moves alone are paced to what the
//! link has shown it can carry ([`Hid::busy`]).

use crate::keys::Modifiers;
use crate::protocol::{Direction, MediaKey, Message, MouseButton};
use std::collections::VecDeque;

/// Report ids, as [`REPORT_MAP`] declares them.
pub const KEYBOARD: u8 = 1;
pub const MOUSE: u8 = 2;
pub const MEDIA: u8 = 3;

/// The HID report descriptor: what each byte of each report means, in the USB HID format every
/// computer already reads.
#[rustfmt::skip]
pub const REPORT_MAP: &[u8] = &[
    // The keyboard.
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, KEYBOARD, // desktop page, keyboard, report 1
    0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7,                 // keys Left Control to Right GUI...
    0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x08, 0x81, 0x02, // ...one bit each
    0x75, 0x08, 0x95, 0x01, 0x81, 0x01,                 // one byte unused
    0x05, 0x08, 0x19, 0x01, 0x29, 0x05,                 // lamps (Num Lock, Caps Lock, ...)
    0x75, 0x01, 0x95, 0x05, 0x91, 0x02,                 // ...one bit each, from the computer
    0x75, 0x03, 0x95, 0x01, 0x91, 0x01,                 // three bits unused
    0x05, 0x07, 0x19, 0x00, 0x2A, 0xFF, 0x00,           // any key...
    0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x06, 0x81, 0x00, // ...six at a time
    0xC0,
    // The mouse.
    0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x85, MOUSE,    // desktop page, mouse, report 2
    0x09, 0x01, 0xA1, 0x00,                             // pointer
    0x05, 0x09, 0x19, 0x01, 0x29, 0x03,                 // buttons 1 to 3...
    0x15, 0x00, 0x25, 0x01, 0x75, 0x01, 0x95, 0x03, 0x81, 0x02, // ...one bit each
    0x75, 0x05, 0x95, 0x01, 0x81, 0x01,                 // five bits unused
    0x05, 0x01, 0x09, 0x30, 0x09, 0x31,                 // x and y...
    0x16, 0x01, 0x80, 0x26, 0xFF, 0x7F, 0x75, 0x10, 0x95, 0x02, 0x81, 0x06, // ...relative, i16
    0x09, 0x38,                                         // wheel...
    0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x01, 0x81, 0x06, // ...relative, i8
    0x05, 0x0C, 0x0A, 0x38, 0x02,                       // sideways wheel (AC Pan)...
    0x95, 0x01, 0x81, 0x06,                             // ...the same
    0xC0, 0xC0,
    // The media keys.
    0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, MEDIA,    // consumer page, control, report 3
    0x19, 0x00, 0x2A, 0xFF, 0x03,                       // any media key...
    0x15, 0x00, 0x26, 0xFF, 0x03, 0x75, 0x10, 0x95, 0x01, 0x81, 0x00, // ...one at a time, u16
    0xC0,
];

/// Points of scrolling for one click of a wheel.
const WHEEL_STEP: f64 = 20.0;
/// How often moves may go out, per second: where it starts, and the slowest and fastest.
const RATE: f64 = 45.0;
const RATE_MIN: f64 = 15.0;
const RATE_MAX: f64 = 60.0;
/// Each quiet move after a busy spell speeds the pace up by this much.
const RATE_RECOVERY: f64 = 1.005;

/// The kind of computer on the other end. A plain keyboard can't ask, so the person says.
/// It decides two things: which way a wheel scrolls (Macs flip a wheel, so that content follows
/// the fingers), and which shortcut a swipe is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Computer {
    #[default]
    Mac,
    Windows,
    Linux,
}

/// One report to send: which one, and its bytes (without the id).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub id: u8,
    pub bytes: Vec<u8>,
}

/// What to do next.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Send this, then say [`Hid::sent`] (or [`Hid::busy`] if Bluetooth wouldn't take it).
    Send(Report),
    /// Only a move is waiting, and it's early: ask again in this many seconds.
    Wait(f64),
    Nothing,
}

/// A report still waiting to go.
#[derive(Debug, Clone, PartialEq)]
enum Waiting {
    /// Moves and scrolls added together, with the buttons held at the time.
    Motion { buttons: u8, dx: f64, dy: f64, wheel: f64, pan: f64 },
    /// Goes exactly as it is.
    Exact(Report),
}

/// The keyboard and mouse as the computer sees them, and what's still to send.
#[derive(Debug, Clone, PartialEq)]
pub struct Hid {
    computer: Computer,
    /// Modifier keys held down themselves (one bit each, Left Control first).
    held_mods: u8,
    /// Modifiers the last key came with: a tapped Shift applies without its own key event.
    key_mods: u8,
    /// Keys held, oldest first.
    keys: Vec<u8>,
    buttons: u8,
    /// Parts of a point, and of a wheel click, too small to send yet.
    left_over: [f64; 4],
    queue: VecDeque<Waiting>,
    /// Moves a second the link is keeping up with.
    rate: f64,
    /// When the last move went.
    last_motion: f64,
}

impl Hid {
    pub fn new(computer: Computer) -> Hid {
        Hid {
            computer,
            held_mods: 0,
            key_mods: 0,
            keys: Vec::new(),
            buttons: 0,
            left_over: [0.0; 4],
            queue: VecDeque::new(),
            rate: RATE,
            last_motion: f64::NEG_INFINITY,
        }
    }

    /// Takes one event. What it means joins the queue.
    pub fn push(mut self, msg: &Message) -> Hid {
        match *msg {
            Message::Key { usage, mods, down } => self.key(usage, mods, down),
            Message::Pointer { dx, dy } => self.motion([f64::from(dx), f64::from(dy), 0.0, 0.0]),
            Message::Scroll { dx, dy } => {
                // A wheel turned up and a finger moved down both bring earlier content into
                // view. A Mac flips wheels (its "natural scrolling"), so it gets the opposite.
                let flip = if self.computer == Computer::Mac { -1.0 } else { 1.0 };
                let (wheel, pan) = (f64::from(dy) * flip, -f64::from(dx) * flip);
                self.motion([0.0, 0.0, wheel / WHEEL_STEP, pan / WHEEL_STEP]);
            }
            Message::Button { button, down } => {
                let bit = match button {
                    MouseButton::Left => 1,
                    MouseButton::Right => 2,
                    MouseButton::Middle => 4,
                };
                self.buttons = if down { self.buttons | bit } else { self.buttons & !bit };
                self.exact(self.report(MOUSE));
            }
            Message::Swipe { direction, .. } => {
                let (mods, key) = swipe_shortcut(self.computer, direction);
                // The modifiers go down first and come up last, as a person does it.
                let after = self.report(KEYBOARD);
                [keyboard(mods, &[]), keyboard(mods, &[key]), keyboard(mods, &[]), after]
                    .into_iter()
                    .for_each(|r| self.exact(r));
            }
            Message::Media { key } => {
                self.exact(media(media_usage(key)));
                self.exact(media(0));
            }
            // Pings, names and handshakes belong to myBoard's own link.
            _ => {}
        }
        self
    }

    fn key(&mut self, usage: u16, mods: Modifiers, down: bool) {
        let Ok(usage) = u8::try_from(usage) else { return };
        if (0xE0..=0xE7).contains(&usage) {
            let bit = 1 << (usage - 0xE0);
            self.held_mods = if down { self.held_mods | bit } else { self.held_mods & !bit };
        } else {
            self.keys.retain(|k| *k != usage);
            if down {
                // Six fit. A seventh takes the oldest one's place, so new typing is never lost.
                if self.keys.len() == 6 {
                    self.keys.remove(0);
                }
                self.keys.push(usage);
            }
            // Our modifier bits are in the same order as HID's left-hand ones.
            self.key_mods = if self.keys.is_empty() { 0 } else { mods.bits() };
        }
        self.exact(self.report(KEYBOARD));
    }

    fn exact(&mut self, r: Report) {
        self.queue.push_back(Waiting::Exact(r));
    }

    /// Adds a move or scroll: to the last one, if that's still waiting.
    fn motion(&mut self, [x, y, w, p]: [f64; 4]) {
        if let Some(Waiting::Motion { dx, dy, wheel, pan, .. }) = self.queue.back_mut() {
            (*dx, *dy, *wheel, *pan) = (*dx + x, *dy + y, *wheel + w, *pan + p);
        } else {
            self.queue.push_back(Waiting::Motion { buttons: self.buttons, dx: x, dy: y, wheel: w, pan: p });
        }
    }

    /// What to send now. Asking changes nothing; [`Hid::sent`] does.
    pub fn next(&self, now: f64) -> Step {
        match self.queue.front() {
            None => Step::Nothing,
            Some(Waiting::Exact(r)) => Step::Send(r.clone()),
            Some(m @ Waiting::Motion { .. }) => {
                let early = self.last_motion + 1.0 / self.rate - now;
                // A key or click behind the move is waiting on it: don't hold that up.
                if early > 0.0005 && self.queue.len() == 1 {
                    return Step::Wait(early);
                }
                Step::Send(self.mouse(m).0)
            }
        }
    }

    /// The report from [`Hid::next`] went out.
    pub fn sent(mut self, now: f64) -> Hid {
        if let Some(m @ Waiting::Motion { .. }) = self.queue.front() {
            let (_, left_over, more) = self.mouse(m);
            self.left_over = left_over;
            self.last_motion = now;
            self.rate = (self.rate * RATE_RECOVERY).min(RATE_MAX);
            if let Some(more) = more {
                self.queue[0] = more; // too far for one report: the rest is next
                return self;
            }
        }
        self.queue.pop_front();
        self
    }

    /// Bluetooth's send buffer is full. Nothing is lost, and moves slow down from here.
    pub fn busy(mut self) -> Hid {
        self.rate = (self.rate * 0.8).max(RATE_MIN);
        self
    }

    /// Lets go of everything held (leaving the app, or pausing).
    pub fn release(mut self) -> Hid {
        (self.held_mods, self.key_mods, self.buttons) = (0, 0, 0);
        self.keys.clear();
        self.exact(self.report(KEYBOARD));
        self.exact(self.report(MOUSE));
        self.exact(media(0));
        self
    }

    /// The report as it stands: what a computer gets when it asks, or first connects.
    pub fn report(&self, id: u8) -> Report {
        match id {
            KEYBOARD => keyboard(self.held_mods | self.key_mods, &self.keys),
            MOUSE => Report { id, bytes: vec![self.buttons, 0, 0, 0, 0, 0, 0] },
            _ => media(0),
        }
    }

    /// A waiting move as a report, the fractions left over, and the rest if it didn't all fit.
    fn mouse(&self, m: &Waiting) -> (Report, [f64; 4], Option<Waiting>) {
        let Waiting::Motion { buttons, dx, dy, wheel, pan } = *m else { unreachable!("only for moves") };
        let l = self.left_over;
        let total = [dx + l[0], dy + l[1], wheel + l[2], pan + l[3]];
        let limit = [32767.0, 32767.0, 127.0, 127.0];
        let whole: [f64; 4] = std::array::from_fn(|i| total[i].trunc().clamp(-limit[i], limit[i]));
        let rest: [f64; 4] = std::array::from_fn(|i| total[i] - whole[i]);
        let bytes = [
            vec![buttons],
            (whole[0] as i16).to_le_bytes().to_vec(),
            (whole[1] as i16).to_le_bytes().to_vec(),
            vec![whole[2] as i8 as u8, whole[3] as i8 as u8],
        ]
        .concat();
        let report = Report { id: MOUSE, bytes };
        if rest.iter().any(|r| r.abs() >= 1.0) {
            let more = Waiting::Motion { buttons, dx: rest[0], dy: rest[1], wheel: rest[2], pan: rest[3] };
            return (report, [0.0; 4], Some(more));
        }
        (report, rest, None)
    }
}

fn keyboard(mods: u8, keys: &[u8]) -> Report {
    let slots = (0..6).map(|i| keys.get(i).copied().unwrap_or(0));
    Report { id: KEYBOARD, bytes: [mods, 0].into_iter().chain(slots).collect() }
}

fn media(usage: u16) -> Report {
    Report { id: MEDIA, bytes: usage.to_le_bytes().to_vec() }
}

/// Each media key's number on HID's consumer page (as docs/EXTERNAL_DEVICES.md lists them).
fn media_usage(k: MediaKey) -> u16 {
    match k {
        MediaKey::VolumeUp => 0xE9,
        MediaKey::VolumeDown => 0xEA,
        MediaKey::Mute => 0xE2,
        MediaKey::BrightnessUp => 0x6F,
        MediaKey::BrightnessDown => 0x70,
        MediaKey::PlayPause => 0xCD,
        MediaKey::Next => 0xB5,
        MediaKey::Previous => 0xB6,
        MediaKey::Apps => 0x1A2,
    }
}

/// The computer's own shortcut for a swipe: (modifiers, key). Sideways changes desktop, up shows
/// every window, down shows the app's windows (Mac) or the desktop.
fn swipe_shortcut(computer: Computer, direction: Direction) -> (u8, u8) {
    const CONTROL: u8 = 1;
    const ALT: u8 = 4;
    const GUI: u8 = 8; // Command, or the Windows key
    const RIGHT: u8 = 0x4F;
    const LEFT: u8 = 0x50;
    const DOWN: u8 = 0x51;
    const UP: u8 = 0x52;
    const TAB: u8 = 0x2B;
    const D: u8 = 0x07;
    const S: u8 = 0x16;
    match (computer, direction) {
        // Fingers going left bring in the desktop to the right.
        (Computer::Mac, Direction::Left) => (CONTROL, RIGHT),
        (Computer::Mac, Direction::Right) => (CONTROL, LEFT),
        (Computer::Mac, Direction::Up) => (CONTROL, UP),
        (Computer::Mac, Direction::Down) => (CONTROL, DOWN),
        (Computer::Windows, Direction::Left) => (CONTROL | GUI, RIGHT),
        (Computer::Windows, Direction::Right) => (CONTROL | GUI, LEFT),
        (Computer::Windows, Direction::Up) => (GUI, TAB),
        // GNOME's shortcuts; other desktops may use their own.
        (Computer::Linux, Direction::Left) => (CONTROL | ALT, RIGHT),
        (Computer::Linux, Direction::Right) => (CONTROL | ALT, LEFT),
        (Computer::Linux, Direction::Up) => (GUI, S),
        (Computer::Windows | Computer::Linux, Direction::Down) => (GUI, D),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::KeyId;

    const A: u16 = 0x04;
    const B: u16 = 0x05;

    fn key(usage: u16, mods: Modifiers, down: bool) -> Message {
        Message::Key { usage, mods, down }
    }

    fn feed(h: Hid, all: &[Message]) -> Hid {
        all.iter().fold(h, Hid::push)
    }

    /// Sends everything waiting, with plenty of time between.
    fn drain(mut h: Hid) -> (Hid, Vec<Report>) {
        let mut out = Vec::new();
        for i in 1.. {
            let now = f64::from(i) * 10.0 + h.last_motion.max(0.0);
            let Step::Send(r) = h.next(now) else { break };
            out.push(r);
            h = h.sent(now);
        }
        (h, out)
    }

    fn reports(all: &[Message]) -> Vec<Report> {
        drain(feed(Hid::new(Computer::Mac), all)).1
    }

    fn bytes(all: &[Message]) -> Vec<Vec<u8>> {
        reports(all).into_iter().map(|r| r.bytes).collect()
    }

    /// Reads the descriptor as a computer does: input bits per report id.
    fn input_bits() -> Vec<(u8, usize)> {
        let (mut at, mut size, mut count, mut id) = (0, 0usize, 0usize, 0u8);
        let (mut found, mut depth): (Vec<(u8, usize)>, i32) = (Vec::new(), 0);
        while at < REPORT_MAP.len() {
            let prefix = REPORT_MAP[at];
            let len = [0, 1, 2, 4][usize::from(prefix & 3)];
            let value = REPORT_MAP.get(at + 1).copied().unwrap_or(0);
            match prefix & 0xFC {
                0x74 => size = value.into(),
                0x94 => count = value.into(),
                0x84 => {
                    id = value;
                    found.push((id, 0));
                }
                0x80 => found.iter_mut().filter(|f| f.0 == id).for_each(|f| f.1 += size * count),
                0xA0 => depth += 1,
                0xC0 => depth -= 1,
                _ => {}
            }
            at += 1 + len;
        }
        assert_eq!((at, depth), (REPORT_MAP.len(), 0), "whole items, and every collection closed");
        found
    }

    #[test]
    fn the_report_map_describes_the_reports_we_send() {
        let h = Hid::new(Computer::Mac);
        let ours: Vec<_> = [KEYBOARD, MOUSE, MEDIA].map(|id| (id, h.report(id).bytes.len() * 8)).into();
        assert_eq!(input_bits(), ours);
    }

    #[test]
    fn a_key_goes_down_and_up() {
        let all = [key(A, Modifiers::NONE, true), key(A, Modifiers::NONE, false)];
        assert_eq!(bytes(&all), [[0, 0, 4, 0, 0, 0, 0, 0], [0; 8]]);
    }

    #[test]
    fn a_tapped_shift_applies_to_its_key_and_is_not_left_behind() {
        // No key event for Shift itself: only the letter says it's shifted.
        let all = [key(A, Modifiers::SHIFT, true), key(A, Modifiers::SHIFT, false)];
        assert_eq!(bytes(&all), [[2, 0, 4, 0, 0, 0, 0, 0], [0; 8]]);
    }

    #[test]
    fn a_held_modifier_stays_down_between_keys() {
        let command = KeyId::from_usage(0xE3).and_then(KeyId::usage).unwrap();
        let all = [
            key(command, Modifiers::COMMAND, true),
            key(A, Modifiers::COMMAND, true),
            key(A, Modifiers::COMMAND, false),
            key(command, Modifiers::NONE, false),
        ];
        let mods: Vec<_> = bytes(&all).iter().map(|b| (b[0], b[2])).collect();
        assert_eq!(mods, [(8, 0), (8, 4), (8, 0), (0, 0)]);
    }

    #[test]
    fn overlapping_keys_are_both_held_and_a_seventh_replaces_the_oldest() {
        let two = bytes(&[key(A, Modifiers::NONE, true), key(B, Modifiers::NONE, true)]);
        assert_eq!(two[1], [0, 0, 4, 5, 0, 0, 0, 0]);
        let seven: Vec<_> = (4..11).map(|u| key(u, Modifiers::NONE, true)).collect();
        assert_eq!(bytes(&seven)[6], [0, 0, 5, 6, 7, 8, 9, 10]);
    }

    #[test]
    fn moves_waiting_together_become_one_and_fractions_are_kept() {
        let step = Message::Pointer { dx: 0.4, dy: -1.5 };
        assert_eq!(bytes(&[step.clone(), step.clone(), step.clone()]), [[0, 1, 0, 0xFC, 0xFF, 0, 0]]);
        // Sent one at a time, slow moves still add up to the same distance.
        let mut h = Hid::new(Computer::Mac);
        let mut x = 0;
        for _ in 0..10 {
            let (next, sent) = drain(h.push(&step));
            h = next;
            x += i16::from_le_bytes([sent[0].bytes[1], sent[0].bytes[2]]);
        }
        assert!((3..=4).contains(&x), "{x}");
    }

    #[test]
    fn a_click_lands_after_the_move_before_it_and_drags_hold_the_button() {
        let go = Message::Pointer { dx: 5.0, dy: 0.0 };
        let click = |down| Message::Button { button: MouseButton::Left, down };
        let sent = bytes(&[go.clone(), click(true), go, click(false)]);
        let seen: Vec<_> = sent.iter().map(|b| (b[0], b[1])).collect();
        assert_eq!(seen, [(0, 5), (1, 0), (1, 5), (0, 0)]);
    }

    #[test]
    fn content_follows_the_fingers_on_every_computer() {
        // A finger moving down 40 points is two wheel clicks up; a Mac flips it itself.
        let wheel = |c| {
            let h = Hid::new(c).push(&Message::Scroll { dx: 20.0, dy: 40.0 });
            let b = drain(h).1.remove(0).bytes;
            (b[5] as i8, b[6] as i8)
        };
        assert_eq!(wheel(Computer::Windows), (2, -1));
        assert_eq!(wheel(Computer::Linux), (2, -1));
        assert_eq!(wheel(Computer::Mac), (-2, 1));
    }

    #[test]
    fn a_scroll_too_long_for_one_report_is_split() {
        let h = Hid::new(Computer::Windows).push(&Message::Scroll { dx: 0.0, dy: 4000.0 });
        let clicks: Vec<_> = drain(h).1.iter().map(|r| r.bytes[5] as i8).collect();
        assert_eq!(clicks, [127, 73]);
    }

    #[test]
    fn a_swipe_presses_the_computers_own_shortcut_and_lets_go() {
        let left = Message::Swipe { fingers: 3, direction: Direction::Left };
        let press = |c| {
            let sent = drain(Hid::new(c).push(&left)).1;
            assert_eq!(sent.last().unwrap().bytes, [0; 8]);
            (sent[1].bytes[0], sent[1].bytes[2])
        };
        assert_eq!(press(Computer::Mac), (0x01, 0x4F));
        assert_eq!(press(Computer::Windows), (0x09, 0x4F));
        assert_eq!(press(Computer::Linux), (0x05, 0x4F));
    }

    #[test]
    fn a_media_key_is_pressed_and_released() {
        let sent = reports(&[Message::Media { key: MediaKey::VolumeUp }]);
        assert_eq!(sent, [Report { id: MEDIA, bytes: vec![0xE9, 0] }, Report { id: MEDIA, bytes: vec![0, 0] }]);
        for k in MediaKey::ALL {
            assert!(media_usage(k) <= 0x3FF, "{k:?} fits the report map");
        }
    }

    #[test]
    fn moves_are_paced_but_keys_and_clicks_never_wait() {
        let go = Message::Pointer { dx: 5.0, dy: 0.0 };
        let h = Hid::new(Computer::Mac).push(&go).sent(1.0).push(&go);
        assert!(matches!(h.next(1.001), Step::Wait(s) if s < 0.03));
        assert!(matches!(h.next(1.03), Step::Send(_)));
        let h = h.push(&key(A, Modifiers::NONE, true));
        assert!(matches!(h.next(1.001), Step::Send(_)), "the key is behind the move");
    }

    #[test]
    fn a_busy_link_slows_moves_down_and_loses_nothing() {
        let go = Message::Pointer { dx: 5.0, dy: 0.0 };
        let h = (0..50).fold(Hid::new(Computer::Mac).push(&go), |h, _| h.busy());
        assert_eq!(h.rate, RATE_MIN);
        assert_eq!(drain(h.push(&go)).1[0].bytes[1], 10);
    }

    #[test]
    fn release_lets_go_of_everything() {
        let held = [
            key(0xE1, Modifiers::SHIFT, true),
            key(A, Modifiers::SHIFT, true),
            Message::Button { button: MouseButton::Left, down: true },
        ];
        let (h, _) = drain(feed(Hid::new(Computer::Mac), &held));
        let (h, sent) = drain(h.release());
        assert!(sent.iter().all(|r| r.bytes.iter().all(|b| *b == 0)), "{sent:?}");
        assert_eq!(sent.len(), 3);
        assert_eq!(h.report(KEYBOARD).bytes, [0; 8]);
    }

    #[test]
    fn nothing_of_myboards_own_link_reaches_a_plain_keyboard() {
        assert!(reports(&[Message::Ping, Message::Name { name: "phone".into() }]).is_empty());
    }
}
