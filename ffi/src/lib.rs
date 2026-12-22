//! # myboard-ffi: the core, as the phone apps see it
//!
//! The iOS app (Swift) can't call Rust directly, so this crate wraps `myboard-core` in a few
//! plain types that [UniFFI](https://mozilla.github.io/uniffi-rs/) turns into Swift (and later
//! Kotlin, for Android). Nothing here decides anything: every rule is in the core. This crate
//! only translates and keeps the current state between calls.
//!
//! What Swift gets:
//!
//! | Swift type   | what it is                                                          |
//! |--------------|---------------------------------------------------------------------|
//! | `Keyboard`   | the board on screen: touches in, events out, plus what to draw      |
//! | `Link`       | one connection to a computer: events in, bytes for the socket out   |
//! | `HidKeyboard` | Bluetooth mode: events in, keyboard and mouse reports out         |
//! | `Event`      | one thing to send: a key, pointer move, click, scroll or swipe      |
//! | `isLocalAddress`, `isPairingCode` | small checks the app makes before dialling |
//! | `readPairLink` | reads the computer's QR code                                       |
//!
//! ## Why objects with a lock inside
//!
//! The core is pure: each reducer takes a state and returns a new one. Swift needs something
//! to hold on to between touches, so `Keyboard` and `Link` each keep their state behind a
//! `Mutex` and swap in the new state after every call. That swap is the only mutation, and it
//! is the "thin imperative shell" around the pure core.

mod hid;
mod keyboard;
mod link;

pub use hid::*;
pub use keyboard::*;
pub use link::*;

use myboard_core::keys::Modifiers;
use myboard_core::protocol::{Direction, MediaKey, Message, MouseButton};

uniffi::setup_scaffolding!();

/// A rectangle in screen points (origin top left).
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl From<myboard_core::geometry::Rect> for Frame {
    fn from(r: myboard_core::geometry::Rect) -> Frame {
        Frame { x: r.x, y: r.y, width: r.width, height: r.height }
    }
}

impl From<Frame> for myboard_core::geometry::Rect {
    fn from(f: Frame) -> Self {
        myboard_core::geometry::Rect::new(f.x, f.y, f.width, f.height)
    }
}

/// One thing for the computer to do. The app never looks inside: it hands each one to
/// `Link.send`, which seals it.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Enum)]
pub enum Event {
    /// A key down or up: USB HID usage and modifier bits (see `core/src/keys.rs`).
    Key {
        usage: u16,
        mods: u8,
        down: bool,
    },
    Pointer {
        dx: f32,
        dy: f32,
    },
    /// Button 0 left, 1 right, 2 middle.
    Button {
        button: u8,
        down: bool,
    },
    Scroll {
        dx: f32,
        dy: f32,
    },
    /// Fingers 2 to 5; direction 0 left, 1 right, 2 up, 3 down.
    Swipe {
        fingers: u8,
        direction: u8,
    },
    /// One press of a media key: 0 louder, 1 quieter, 2 mute, 3 brighter, 4 dimmer, 5 play or
    /// pause, 6 next, 7 back, 8 the app launcher (`protocol.rs` `MediaKey`).
    Media {
        key: u8,
    },
}

impl Event {
    /// From a core message, for the kinds the phone sends while typing.
    fn from_message(m: &Message) -> Option<Event> {
        Some(match *m {
            Message::Key { usage, mods, down } => Event::Key { usage, mods: mods.bits(), down },
            Message::Pointer { dx, dy } => Event::Pointer { dx, dy },
            Message::Button { button, down } => Event::Button { button: button.to_byte(), down },
            Message::Scroll { dx, dy } => Event::Scroll { dx, dy },
            Message::Swipe { fingers, direction } => Event::Swipe { fingers, direction: direction.to_byte() },
            Message::Media { key } => Event::Media { key: key.to_byte() },
            _ => return None,
        })
    }

    /// Back to a core message; `None` if a number is out of range.
    fn to_message(self) -> Option<Message> {
        Some(match self {
            Event::Key { usage, mods, down } => Message::Key { usage, mods: Modifiers::from_bits(mods)?, down },
            Event::Pointer { dx, dy } => Message::Pointer { dx, dy },
            Event::Button { button, down } => Message::Button { button: MouseButton::from_byte(button)?, down },
            Event::Scroll { dx, dy } => Message::Scroll { dx, dy },
            Event::Swipe { fingers, direction } => {
                Message::Swipe { fingers, direction: Direction::from_byte(direction)? }
            }
            Event::Media { key } => Message::Media { key: MediaKey::from_byte(key)? },
        })
    }
}

/// Whether `address` (as the connection reports it) is on the local network. `own_addresses`
/// are this phone's own addresses, so a public IPv6 address on the same /64 counts as local
/// (see `privacy::is_local`).
#[uniffi::export]
pub fn is_local_address(address: String, own_addresses: Vec<String>) -> bool {
    let prefixes: Vec<_> = own_addresses.iter().filter_map(|a| myboard_core::privacy::prefix64(a)).collect();
    myboard_core::privacy::is_local(&address, &prefixes)
}

/// Whether the text is a pairing code (six digits).
#[uniffi::export]
pub fn is_pairing_code(text: String) -> bool {
    myboard_core::pairing::PairingCode::parse(text.trim()).is_some()
}

/// A scanned pairing link (the computer's QR code): the code, the computer's name, and local
/// addresses to try if Bonjour can't find it.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PairLink {
    pub code: String,
    pub name: String,
    pub addresses: Vec<String>,
}

/// Reads a scanned pairing link (`myboard://pair?...`, see `core/src/pairlink.rs`). `None`
/// for anything else, so a random QR code does nothing.
#[uniffi::export]
pub fn read_pair_link(text: String) -> Option<PairLink> {
    myboard_core::pairlink::parse(text.trim()).map(|p| PairLink {
        code: p.code.digits(),
        name: p.name,
        addresses: p.addresses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_round_trip_and_bad_numbers_are_refused() {
        let all = [
            Event::Key { usage: 4, mods: 2, down: true },
            Event::Pointer { dx: 1.5, dy: -2.0 },
            Event::Button { button: 1, down: false },
            Event::Scroll { dx: 0.0, dy: 3.0 },
            Event::Swipe { fingers: 3, direction: 2 },
            Event::Media { key: 8 },
        ];
        for e in all {
            assert_eq!(Event::from_message(&e.to_message().unwrap()), Some(e));
        }
        assert_eq!(Event::Key { usage: 4, mods: 0x10, down: true }.to_message(), None);
        assert_eq!(Event::Button { button: 9, down: true }.to_message(), None);
        assert_eq!(Event::Media { key: 9 }.to_message(), None);
    }

    #[test]
    fn address_and_code_checks() {
        assert!(is_local_address("192.168.1.20".into(), vec![]));
        assert!(!is_local_address("8.8.8.8".into(), vec![]));
        let own = vec!["2601:640:8000:12a0::99".to_string()];
        assert!(is_local_address("2601:640:8000:12a0::1".into(), own));
        assert!(is_pairing_code(" 042917 ".into()));
        assert!(!is_pairing_code("42917".into()));
    }
}
