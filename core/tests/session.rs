//! Whole connections through `session`: a phone and a host passing bytes, as the apps will,
//! minus the sockets. Pairing then typing, reconnecting with the kept key, and every way it can
//! go wrong ending with the reason the person sees.

use myboard_core::keys::Modifiers;
use myboard_core::pairing::{PairedKey, PairingCode};
use myboard_core::protocol::{self, Message};
use myboard_core::session::{Ended, HostOutput, HostSession, PhoneOutput, PhoneSession};

const A_DOWN: Message = Message::Key { usage: 0x04, mods: Modifiers::NONE, down: true };

fn code(s: &str) -> PairingCode {
    PairingCode::parse(s).unwrap()
}

/// The bytes a list of outputs asks to write, in order.
fn host_writes(out: &[HostOutput]) -> Vec<u8> {
    out.iter().flat_map(|o| if let HostOutput::Write(b) = o { b.clone() } else { vec![] }).collect()
}
fn phone_writes(out: &[PhoneOutput]) -> Vec<u8> {
    out.iter().flat_map(|o| if let PhoneOutput::Write(b) = o { b.clone() } else { vec![] }).collect()
}

/// Passes bytes back and forth until neither side has anything more to say. Returns both
/// sessions and everything each side was told to do.
fn converse(
    phone: PhoneSession,
    host: HostSession,
    first: Vec<u8>,
) -> (PhoneSession, HostSession, Vec<PhoneOutput>, Vec<HostOutput>) {
    let (mut phone, mut host, mut to_host) = (phone, host, first);
    let (mut phone_log, mut host_log) = (Vec::new(), Vec::new());
    for _ in 0..8 {
        if to_host.is_empty() {
            break;
        }
        // Feed the host in small pieces, as TCP might.
        let (h, out) = to_host.chunks(7).fold((host, Vec::new()), |(h, mut all), piece| {
            let (h, out) = h.receive(piece);
            all.extend(out);
            (h, all)
        });
        host = h;
        let to_phone = host_writes(&out);
        host_log.extend(out);
        let (p, out) = phone.receive(&to_phone);
        phone = p;
        to_host = phone_writes(&out);
        phone_log.extend(out);
    }
    (phone, host, phone_log, host_log)
}

fn paired_key(log: &[PhoneOutput]) -> Option<PairedKey> {
    log.iter().find_map(|o| if let PhoneOutput::Paired(k) = o { Some(k.clone()) } else { None })
}

#[test]
fn pair_then_type_on_the_same_connection() {
    let (phone, first) = PhoneSession::pair(code("042917"), &[1; 32], "Test phone");
    let host = HostSession::new(vec![], Some(code("042917")), [2; 32]);
    let (phone, host, phone_log, host_log) = converse(phone, host, first);

    // Both kept the same key, the channel opened, and the phone's name arrived sealed.
    let key = paired_key(&phone_log).expect("the phone paired");
    assert!(host_log.contains(&HostOutput::Paired(key)));
    assert!(phone_log.contains(&PhoneOutput::Opened) && phone.is_open() && host.is_open());
    assert!(host_log.contains(&HostOutput::Opened(0)));
    assert!(host_log.contains(&HostOutput::Named("Test phone".into())));
    // The sealed name is written before the app hears "opened", so anything the app sends
    // after that is sealed after the name, and the seals stay in order.
    let opened = phone_log.iter().position(|o| *o == PhoneOutput::Opened).unwrap();
    assert!(matches!(phone_log[opened - 1], PhoneOutput::Write(_)));

    // Typing goes through and arrives as input.
    let (_, bytes) = phone.send(&A_DOWN);
    let (_, out) = host.receive(&bytes.expect("open: sealed bytes to write"));
    assert_eq!(out, vec![HostOutput::Input(A_DOWN)]);
}

#[test]
fn a_kept_key_reconnects_without_a_code_and_pings_echo() {
    let key = PairedKey::from_bytes([7; 32]);
    let (phone, first) = PhoneSession::connect(&key, "Test phone");
    let host = HostSession::new(vec![PairedKey::from_bytes([1; 32]), key], None, [2; 32]);
    let (phone, host, phone_log, host_log) = converse(phone, host, first);
    assert!(phone_log.contains(&PhoneOutput::Opened));
    assert!(host_log.contains(&HostOutput::Opened(1)), "the second kept key matched");

    // A ping is echoed (the phone times the round trip), and is never input.
    let (phone, ping) = phone.send(&Message::Ping);
    let (_, out) = host.receive(&ping.unwrap());
    assert!(!out.iter().any(|o| matches!(o, HostOutput::Input(_))));
    let (_, phone_out) = phone.receive(&host_writes(&out));
    assert_eq!(phone_out, vec![PhoneOutput::Pong]);
}

#[test]
fn a_wrong_code_ends_both_sides_and_the_phone_can_say_why() {
    let (phone, first) = PhoneSession::pair(code("111111"), &[1; 32], "p");
    let host = HostSession::new(vec![], Some(code("222222")), [2; 32]);
    let (phone, host, phone_log, host_log) = converse(phone, host, first);
    assert!(host_log.contains(&HostOutput::WrongCode));
    assert_eq!(host.ended(), Some(Ended::WrongCode));
    assert!(paired_key(&phone_log).is_none());
    // The host hangs up without a word; the phone knows it was waiting for the confirmation.
    assert_eq!(phone.hung_up(), Ended::WrongCode);
}

#[test]
fn pairing_needs_a_code_on_screen_and_uses_it_once() {
    let (phone, first) = PhoneSession::pair(code("042917"), &[1; 32], "p");
    let host = HostSession::new(vec![], None, [2; 32]);
    let (phone, host, _, _) = converse(phone, host, first);
    assert_eq!(host.ended(), Some(Ended::NotPairing));
    assert_eq!(phone.hung_up(), Ended::NotPairing);
}

#[test]
fn an_unpaired_phone_is_turned_away() {
    let (phone, first) = PhoneSession::connect(&PairedKey::from_bytes([9; 32]), "p");
    let host = HostSession::new(vec![PairedKey::from_bytes([7; 32])], None, [2; 32]);
    let (phone, host, _, host_log) = converse(phone, host, first);
    assert_eq!(host.ended(), Some(Ended::NotPaired));
    assert!(!host_log.iter().any(|o| matches!(o, HostOutput::Opened(_))));
    assert_eq!(phone.hung_up(), Ended::NotPaired);
}

#[test]
fn nothing_typed_leaves_the_phone_before_the_channel_opens() {
    let (pairing, _) = PhoneSession::pair(code("042917"), &[1; 32], "p");
    assert_eq!(pairing.send(&A_DOWN).1, None);
    let (connecting, _) = PhoneSession::connect(&PairedKey::from_bytes([7; 32]), "p");
    assert_eq!(connecting.send(&A_DOWN).1, None);
}

#[test]
fn the_host_never_acts_on_an_event_in_the_clear() {
    // At every stage: before Hello, after Hello, and with the channel open.
    let clear = protocol::encode(&A_DOWN);
    let host = HostSession::new(vec![PairedKey::from_bytes([7; 32])], None, [2; 32]);
    let (host, out) = host.receive(&clear);
    assert!(out.is_empty());
    let hello = protocol::encode(&Message::Hello { version: protocol::VERSION });
    let (_, out) = host.receive(&[hello, clear.clone()].concat());
    assert!(out.is_empty());

    let (phone, first) = PhoneSession::connect(&PairedKey::from_bytes([7; 32]), "p");
    let host = HostSession::new(vec![PairedKey::from_bytes([7; 32])], None, [2; 32]);
    let (_, host, _, _) = converse(phone, host, first);
    let (host, out) = host.receive(&clear);
    assert!(out.is_empty() && host.is_open());
}

#[test]
fn a_tampered_frame_ends_the_session() {
    let (phone, first) = PhoneSession::connect(&PairedKey::from_bytes([7; 32]), "p");
    let host = HostSession::new(vec![PairedKey::from_bytes([7; 32])], None, [2; 32]);
    let (phone, host, _, _) = converse(phone, host, first);
    let (_, bytes) = phone.send(&A_DOWN);
    let mut bytes = bytes.unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    let (host, out) = host.receive(&bytes);
    assert_eq!(out, vec![HostOutput::Ended(Ended::Broken)]);
    assert_eq!(host.ended(), Some(Ended::Broken));
}

#[test]
fn another_version_is_refused_with_a_reason() {
    let host = HostSession::new(vec![], None, [2; 32]);
    let (host, _) = host.receive(&protocol::encode(&Message::Hello { version: 99 }));
    assert!(matches!(host.ended(), Some(Ended::Version(_))));
}
