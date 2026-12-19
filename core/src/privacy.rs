//! Privacy rules that can be written as plain functions, shared by every app.
//!
//! - [`is_local`]: only addresses on your own network may connect. Both ends check every
//!   connection with it (docs/PRIVACY.md, guarantee 2).
//! - [`redact`]: the only way myBoard describes an event in a log: its kind, never which key
//!   or where the pointer went (guarantee 5).
//! - [`accept_in_the_clear`]: what a side may act on before the channel is encrypted: only
//!   handshake frames, never an event (guarantee 4).
//!
//! The apps read their own network interfaces (that's I/O) and pass the prefixes in.

use crate::protocol::Message;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// An IPv6 /64 prefix: the first four 16-bit groups of an address.
pub type Prefix64 = [u16; 4];

/// Reads an address as the OS reports it: `192.168.1.4`, `fe80::1%en0` (the `%interface` part
/// is dropped), or `[2001:db8::1]`.
pub fn parse_address(address: &str) -> Option<IpAddr> {
    let host = address.trim_start_matches('[').trim_end_matches(']');
    let host = host.split('%').next().unwrap_or(host);
    host.parse().ok()
}

/// An IPv6 address's /64 prefix; `None` for anything that isn't IPv6.
pub fn prefix64(address: &str) -> Option<Prefix64> {
    match parse_address(address)? {
        IpAddr::V6(v6) => Some(first_four(&v6)),
        IpAddr::V4(_) => None,
    }
}

fn first_four(v6: &Ipv6Addr) -> Prefix64 {
    let s = v6.segments();
    [s[0], s[1], s[2], s[3]]
}

/// Whether an address is on the local network, and so may connect:
///
/// - IPv4: 10/8, 172.16/12, 192.168/16 (private), 169.254/16 (link-local), 127/8 (loopback);
/// - IPv6: `::1`, `fe80::/10` (link-local), `fc00::/7` (unique local), and IPv4-mapped
///   addresses by the IPv4 rules;
/// - a public IPv6 address on the same /64 as one of this device's own (`on_link`). Home
///   networks often give every device a public IPv6 address, and Bonjour may connect over it.
///
/// Anything else, such as an address on the internet or text that isn't an address, is not.
pub fn is_local(address: &str, on_link: &[Prefix64]) -> bool {
    match parse_address(address) {
        Some(IpAddr::V4(v4)) => is_local_v4(v4),
        Some(IpAddr::V6(v6)) => match v6.to_ipv4_mapped() {
            Some(v4) => is_local_v4(v4),
            None => is_local_v6(v6) || on_link.contains(&first_four(&v6)),
        },
        None => false,
    }
}

fn is_local_v4(a: Ipv4Addr) -> bool {
    a.is_private() || a.is_link_local() || a.is_loopback()
}

fn is_local_v6(a: Ipv6Addr) -> bool {
    let first = a.segments()[0];
    a.is_loopback() || first & 0xFFC0 == 0xFE80 || first & 0xFE00 == 0xFC00
}

/// An event's kind and nothing more: "key", "pointer", "button", "scroll", "swipe", "media", "ping" or "name",
/// or "handshake" for the frames that set up the channel.
pub fn redact(msg: &Message) -> &'static str {
    match msg {
        Message::Key { .. } => "key",
        Message::Pointer { .. } => "pointer",
        Message::Button { .. } => "button",
        Message::Scroll { .. } => "scroll",
        Message::Swipe { .. } => "swipe",
        Message::Media { .. } => "media",
        Message::Ping => "ping",
        Message::Name { .. } => "name",
        Message::Hello { .. }
        | Message::Pair { .. }
        | Message::Confirm { .. }
        | Message::Noise { .. }
        | Message::Sealed { .. } => "handshake",
    }
}

/// Whether a message that arrived **unencrypted** may be acted on. Only handshake frames: a
/// key, click or name in the clear is dropped, whoever sent it.
pub fn accept_in_the_clear(msg: &Message) -> bool {
    !msg.travels_sealed()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Modifiers;
    use crate::protocol::{Direction, MediaKey, MouseButton};

    #[test]
    fn only_local_addresses_are_accepted() {
        // Ported from Duo Keys (`onlyLocalAddressesAreAccepted`).
        let local = [
            "10.0.0.5",
            "172.16.4.1",
            "172.31.255.255",
            "192.168.1.20",
            "169.254.3.3",
            "127.0.0.1",
            "::1",
            "fe80::1c2b:3aff:fe4d:1234%en0",
            "fd12:3456:789a::1",
            "::ffff:192.168.1.9",
            "[fe80::1]",
        ];
        let not_local = [
            "8.8.8.8",
            "172.32.0.1",
            "192.169.0.1",
            "2001:4860:4860::8888",
            "::ffff:8.8.8.8",
            "localhost",
            "",
            "999.1.1.1",
            "fe80::1::2",
        ];
        for a in local {
            assert!(is_local(a, &[]), "{a} should be local");
        }
        for a in not_local {
            assert!(!is_local(a, &[]), "{a} should not be local");
        }
    }

    #[test]
    fn public_ipv6_on_our_own_subnet_counts_as_local() {
        let ours = prefix64("2601:640:8000:12a0:1c2b:3aff:fe4d:99").unwrap();
        assert_eq!(ours, [0x2601, 0x640, 0x8000, 0x12a0]);
        assert!(is_local("2601:640:8000:12a0::abcd", &[ours]));
        assert!(!is_local("2601:640:8000:12a1::abcd", &[ours]));
        assert!(!is_local("2001:4860:4860::8888", &[ours]));
        // Shortened forms expand before comparing.
        assert_eq!(prefix64("2601:0:0:12::1"), Some([0x2601, 0, 0, 0x12]));
        assert_eq!(prefix64("192.168.1.1"), None);
    }

    #[test]
    fn logs_never_name_a_key_or_a_position() {
        // Ported from Duo Keys (`logsNeverNameAKeyOrAPosition`): every key and every position
        // redacts to the same word.
        let keys = (0u16..=0xE7)
            .flat_map(|usage| [true, false].map(|down| Message::Key { usage, mods: Modifiers::SHIFT, down }));
        assert!(keys.map(|m| redact(&m)).all(|r| r == "key"));
        for (m, want) in [
            (Message::Pointer { dx: 123.0, dy: -4.5 }, "pointer"),
            (Message::Scroll { dx: 0.0, dy: 40.0 }, "scroll"),
            (Message::Swipe { fingers: 3, direction: Direction::Left }, "swipe"),
            (Message::Media { key: MediaKey::VolumeUp }, "media"),
            (Message::Button { button: MouseButton::Right, down: true }, "button"),
            (Message::Name { name: "Sean's phone".into() }, "name"),
            (Message::Sealed { bytes: vec![0x42; 20] }, "handshake"),
        ] {
            assert_eq!(redact(&m), want);
        }
    }

    #[test]
    fn events_in_the_clear_are_dropped() {
        assert!(!accept_in_the_clear(&Message::Key { usage: 4, mods: Modifiers::NONE, down: true }));
        assert!(!accept_in_the_clear(&Message::Pointer { dx: 1.0, dy: 1.0 }));
        assert!(!accept_in_the_clear(&Message::Name { name: "x".into() }));
        assert!(!accept_in_the_clear(&Message::Ping));
        assert!(!accept_in_the_clear(&Message::Swipe { fingers: 3, direction: Direction::Up }));
        assert!(!accept_in_the_clear(&Message::Media { key: MediaKey::Mute }));
        assert!(accept_in_the_clear(&Message::Hello { version: 2 }));
        assert!(accept_in_the_clear(&Message::Noise { msg: vec![1] }));
        assert!(accept_in_the_clear(&Message::Sealed { bytes: vec![1] }));
    }
}
