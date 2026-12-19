//! What one event from the phone means on this Mac, as plain values. Pure: no CGEvent here.
//!
//! [`plan`] takes the event, what the host remembers ([`Held`]), where the pointer is now and
//! the screen's bounds, and returns the new memory plus a list of [`Post`]s. The shell
//! (`mac.rs`) turns each `Post` into a real CGEvent. Keeping the decisions here means every
//! one of them is tested on any computer, Mac or not.

use myboard_core::keys::{self, KeyId, Modifiers};
use myboard_core::protocol::{Direction, MediaKey, Message, MouseButton};

/// macOS modifier flags (`CGEventFlags`), as numbers.
pub mod flags {
    pub const SHIFT: u64 = 0x0002_0000;
    pub const CONTROL: u64 = 0x0004_0000;
    pub const OPTION: u64 = 0x0008_0000;
    pub const COMMAND: u64 = 0x0010_0000;
    /// A real keyboard sets these on the arrow keys (and Fn on the other function-row and
    /// navigation keys). macOS's own shortcuts, such as Control+arrow for Spaces and Mission
    /// Control, ignore an arrow without them.
    pub const NUMERIC_PAD: u64 = 0x0020_0000;
    pub const SECONDARY_FN: u64 = 0x0080_0000;
}

/// Mac key codes.
mod code {
    pub const CONTROL: u16 = 59;
    /// Left, right, down, up.
    pub const ARROWS: [u16; 4] = [123, 124, 125, 126];
    /// F1 to F12, Home, End, Page Up and Down, forward delete: the keys a Mac keyboard sends
    /// with Fn set.
    pub const FN_KEYS: [u16; 17] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 115, 119, 116, 121, 117];
}

/// The flags a real keyboard adds to `code` (Fn and keypad on the arrows).
fn key_flags(code: u16) -> u64 {
    if code::ARROWS.contains(&code) {
        flags::NUMERIC_PAD | flags::SECONDARY_FN
    } else if code::FN_KEYS.contains(&code) {
        flags::SECONDARY_FN
    } else {
        0
    }
}

/// The number macOS gives each special key on a Mac keyboard's top row (`NX_KEYTYPE_…` in
/// IOKit's `ev_keymap.h`). These aren't key codes: they travel as "system defined" events.
pub fn nx_key(k: MediaKey) -> i64 {
    match k {
        MediaKey::VolumeUp => 0,       // NX_KEYTYPE_SOUND_UP
        MediaKey::VolumeDown => 1,     // NX_KEYTYPE_SOUND_DOWN
        MediaKey::BrightnessUp => 2,   // NX_KEYTYPE_BRIGHTNESS_UP
        MediaKey::BrightnessDown => 3, // NX_KEYTYPE_BRIGHTNESS_DOWN
        MediaKey::Mute => 7,           // NX_KEYTYPE_MUTE
        MediaKey::Apps => 13,          // NX_KEYTYPE_LAUNCH_PANEL
        MediaKey::PlayPause => 16,     // NX_KEYTYPE_PLAY
        MediaKey::Next => 19,          // NX_KEYTYPE_FAST: what a Mac keyboard's ⏭ key sends
        MediaKey::Previous => 20,      // NX_KEYTYPE_REWIND: and its ⏮ key
    }
}

/// Two clicks closer than this (seconds and points) make a double click.
pub const DOUBLE_CLICK_TIME: f64 = 0.5;
pub const DOUBLE_CLICK_DISTANCE: f64 = 4.0;

/// One thing to post to macOS.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Post {
    /// A key down or up: Mac virtual key code and modifier flags.
    Key { code: u16, down: bool, flags: u64 },
    /// Move the pointer to (x, y). `drag`: a button is held, so it's a drag.
    Move { x: f64, y: f64, drag: Option<MouseButton> },
    /// A button down or up at (x, y); `count` 2 is the second click of a double click.
    Click { button: MouseButton, down: bool, x: f64, y: f64, count: i64 },
    /// Scroll by whole points (vertical, horizontal).
    Scroll { dy: i32, dx: i32 },
    /// A top-row special key down or up: its `NX_KEYTYPE_…` number ([`nx_key`]).
    Special { key: i64, down: bool },
}

/// A rectangle of screen space, in the Mac's points (origin top left, like CGEvent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// What the host remembers between events: buttons held, and the last click (for doubles).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Held {
    pub buttons: Vec<MouseButton>,
    /// The last button press: which, when, where, and its click count.
    pub last_click: Option<(MouseButton, f64, f64, f64, i64)>,
}

/// Modifier bits from the phone -> macOS flags.
pub fn mac_flags(m: Modifiers) -> u64 {
    [
        (Modifiers::SHIFT, flags::SHIFT),
        (Modifiers::CONTROL, flags::CONTROL),
        (Modifiers::OPTION, flags::OPTION),
        (Modifiers::COMMAND, flags::COMMAND),
    ]
    .iter()
    .filter(|(bit, _)| m.contains(*bit))
    .fold(0, |all, (_, flag)| all | flag)
}

/// What a swipe does on a Mac, matching its own trackpad (see `docs/REAR_TRACKPAD.md`):
/// sideways switches Spaces, up shows Mission Control, down shows the app's windows.
pub fn swipe_hotkey(direction: Direction) -> (KeyId, Modifiers) {
    let key = match direction {
        // Fingers going left bring in the Space to the right, like the Mac's trackpad.
        Direction::Left => KeyId::Right,
        Direction::Right => KeyId::Left,
        Direction::Up => KeyId::Up,
        Direction::Down => KeyId::Down,
    };
    (key, Modifiers::CONTROL)
}

/// The plan for one event. `pointer` is where the pointer is now; `now` is in seconds.
pub fn plan(msg: &Message, held: &Held, pointer: (f64, f64), screen: Bounds, now: f64) -> (Held, Vec<Post>) {
    match *msg {
        Message::Key { usage, mods, down } => {
            let post = keys::mac_virtual_key(usage).map(|code| Post::Key {
                code,
                down,
                flags: mac_flags(mods) | key_flags(code),
            });
            (held.clone(), post.into_iter().collect())
        }
        Message::Pointer { dx, dy } => {
            let x = (pointer.0 + f64::from(dx)).clamp(screen.x, screen.x + screen.width - 1.0);
            let y = (pointer.1 + f64::from(dy)).clamp(screen.y, screen.y + screen.height - 1.0);
            (held.clone(), vec![Post::Move { x, y, drag: held.buttons.first().copied() }])
        }
        Message::Button { button, down } => {
            let (x, y) = pointer;
            let count = if down { click_count(held, button, now, x, y) } else { held_count(held, button) };
            let buttons = if down {
                held.buttons.iter().copied().chain([button]).collect()
            } else {
                held.buttons.iter().copied().filter(|b| *b != button).collect()
            };
            let last_click = if down { Some((button, now, x, y, count)) } else { held.last_click };
            (Held { buttons, last_click }, vec![Post::Click { button, down, x, y, count }])
        }
        Message::Scroll { dx, dy } => {
            (held.clone(), vec![Post::Scroll { dy: dy.round() as i32, dx: dx.round() as i32 }])
        }
        Message::Swipe { direction, .. } => {
            let (key, mods) = swipe_hotkey(direction);
            let code = key.usage().and_then(keys::mac_virtual_key).expect("arrow keys have Mac codes");
            let f = mac_flags(mods);
            // Control pressed and let go around the arrow, as a person does: some Macs only take
            // the Spaces and Mission Control shortcuts that way.
            let posts = vec![
                Post::Key { code: code::CONTROL, down: true, flags: f },
                Post::Key { code, down: true, flags: f | key_flags(code) },
                Post::Key { code, down: false, flags: f | key_flags(code) },
                Post::Key { code: code::CONTROL, down: false, flags: 0 },
            ];
            (held.clone(), posts)
        }
        // Pressed and let go, as the key on a Mac keyboard.
        Message::Media { key } => {
            let key = nx_key(key);
            (held.clone(), vec![Post::Special { key, down: true }, Post::Special { key, down: false }])
        }
        // Handshake frames, pings and names never get here; nothing to post for them.
        _ => (held.clone(), Vec::new()),
    }
}

/// The click count for a press: one more than the last if it's the same button, soon, nearby.
fn click_count(held: &Held, button: MouseButton, now: f64, x: f64, y: f64) -> i64 {
    match held.last_click {
        Some((b, t, lx, ly, n))
            if b == button && now - t <= DOUBLE_CLICK_TIME && (x - lx).hypot(y - ly) <= DOUBLE_CLICK_DISTANCE =>
        {
            n + 1
        }
        _ => 1,
    }
}

/// A release carries the same count as its press.
fn held_count(held: &Held, button: MouseButton) -> i64 {
    held.last_click.filter(|c| c.0 == button).map_or(1, |c| c.4)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Bounds = Bounds { x: 0.0, y: 0.0, width: 1440.0, height: 900.0 };

    #[test]
    fn keys_become_mac_key_codes_with_flags() {
        let msg = Message::Key { usage: 0x04, mods: Modifiers::SHIFT | Modifiers::COMMAND, down: true };
        let (_, posts) = plan(&msg, &Held::default(), (0.0, 0.0), SCREEN, 0.0);
        assert_eq!(posts, vec![Post::Key { code: 0, down: true, flags: flags::SHIFT | flags::COMMAND }]);
    }

    #[test]
    fn the_pointer_stays_on_screen() {
        let (_, posts) = plan(&Message::Pointer { dx: -50.0, dy: 5000.0 }, &Held::default(), (10.0, 10.0), SCREEN, 0.0);
        assert_eq!(posts, vec![Post::Move { x: 0.0, y: 899.0, drag: None }]);
    }

    #[test]
    fn moving_with_a_button_held_drags() {
        let down = Message::Button { button: MouseButton::Left, down: true };
        let (held, _) = plan(&down, &Held::default(), (100.0, 100.0), SCREEN, 0.0);
        let (_, posts) = plan(&Message::Pointer { dx: 5.0, dy: 0.0 }, &held, (100.0, 100.0), SCREEN, 0.1);
        assert_eq!(posts, vec![Post::Move { x: 105.0, y: 100.0, drag: Some(MouseButton::Left) }]);
        let up = Message::Button { button: MouseButton::Left, down: false };
        let (held, _) = plan(&up, &held, (105.0, 100.0), SCREEN, 0.2);
        assert!(held.buttons.is_empty());
    }

    #[test]
    fn two_quick_clicks_in_place_are_a_double_click() {
        let click = |held: &Held, down, t| {
            plan(&Message::Button { button: MouseButton::Left, down }, held, (50.0, 50.0), SCREEN, t)
        };
        let (h, _) = click(&Held::default(), true, 0.0);
        let (h, _) = click(&h, false, 0.05);
        let (h, posts) = click(&h, true, 0.2);
        assert!(matches!(posts[0], Post::Click { count: 2, .. }));
        let (h, posts) = click(&h, false, 0.25);
        assert!(matches!(posts[0], Post::Click { count: 2, down: false, .. }));
        // Much later it's a single click again.
        let (_, posts) = click(&h, true, 5.0);
        assert!(matches!(posts[0], Post::Click { count: 1, .. }));
    }

    #[test]
    fn a_swipe_is_a_control_arrow_like_the_mac_trackpad() {
        let msg = Message::Swipe { fingers: 3, direction: Direction::Up };
        let (_, posts) = plan(&msg, &Held::default(), (0.0, 0.0), SCREEN, 0.0);
        let up = keys::mac_virtual_key(KeyId::Up.usage().unwrap()).unwrap();
        let arrow = flags::CONTROL | flags::NUMERIC_PAD | flags::SECONDARY_FN;
        assert_eq!(posts[0], Post::Key { code: code::CONTROL, down: true, flags: flags::CONTROL });
        assert_eq!(posts[1], Post::Key { code: up, down: true, flags: arrow }, "with the arrow's own Fn flags");
        assert_eq!(posts[2], Post::Key { code: up, down: false, flags: arrow });
        assert_eq!(posts[3], Post::Key { code: code::CONTROL, down: false, flags: 0 });
    }

    #[test]
    fn a_media_key_is_pressed_and_let_go_like_the_macs_own() {
        let (_, posts) = plan(&Message::Media { key: MediaKey::VolumeUp }, &Held::default(), (0.0, 0.0), SCREEN, 0.0);
        assert_eq!(posts, vec![Post::Special { key: 0, down: true }, Post::Special { key: 0, down: false }]);
        // Every key has its own number.
        let mut numbers: Vec<i64> = MediaKey::ALL.iter().map(|&k| nx_key(k)).collect();
        numbers.sort();
        numbers.dedup();
        assert_eq!(numbers.len(), MediaKey::ALL.len());
    }

    #[test]
    fn scrolls_round_to_whole_points() {
        let (_, posts) = plan(&Message::Scroll { dx: 0.4, dy: -2.6 }, &Held::default(), (0.0, 0.0), SCREEN, 0.0);
        assert_eq!(posts, vec![Post::Scroll { dy: -3, dx: 0 }]);
    }
}
