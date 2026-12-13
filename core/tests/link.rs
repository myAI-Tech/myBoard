//! A whole connection, as bytes on the wire: the phone pairs with a code, both sides keep the
//! key, the channel opens, and typing arrives sealed. Then a reconnect with the kept key, and
//! the ways a stranger on the network is turned away.
//!
//! Each side here is just the core's functions called in order: what the iOS shell and the
//! host apps will do, minus the sockets.

use myboard_core::channel::{self, ChannelError};
use myboard_core::keys::Modifiers;
use myboard_core::pairing::{self, PairError, PairedKey, PairingCode, Role};
use myboard_core::privacy;
use myboard_core::protocol::{self, Message};

/// Sends a message: encode it, then decode it on the other side as a stream would.
fn wire(msg: &Message) -> Message {
    let (mut got, rest) = frames(&protocol::encode(msg));
    assert!(rest.is_empty() && got.len() == 1);
    got.remove(0)
}

/// The whole frames at the front of `buf` (all must decode) and the bytes left over.
fn frames(buf: &[u8]) -> (Vec<Message>, Vec<u8>) {
    let (got, rest) = protocol::split(buf);
    (got.into_iter().map(Result::unwrap).collect(), rest.to_vec())
}

/// Pairs over the wire. Returns each side's result.
fn pair(phone_code: &str, host_code: &str) -> (Result<PairedKey, PairError>, Result<PairedKey, PairError>) {
    let code = |s| PairingCode::parse(s).unwrap();

    // Phone: Hello, then its SPAKE2 message.
    let Message::Hello { version } = wire(&Message::Hello { version: protocol::VERSION }) else { panic!() };
    assert!(protocol::check_version(version).is_ok());
    let (phone, msg) = pairing::start(Role::Phone, code(phone_code), &[7; 32]);
    let Message::Pair { msg: at_host } = wire(&Message::Pair { msg }) else { panic!() };

    // Host: its SPAKE2 message back.
    let (host, msg) = pairing::start(Role::Host, code(host_code), &[9; 32]);
    let Message::Pair { msg: at_phone } = wire(&Message::Pair { msg }) else { panic!() };
    let host = pairing::finish(host, &at_host).unwrap();
    let phone = pairing::finish(phone, &at_phone).unwrap();

    // Phone confirms first; the host checks before confirming back.
    let Message::Confirm { proof } = wire(&Message::Confirm { proof: pairing::confirmation(&phone) }) else { panic!() };
    let host_key = pairing::check(&host, &proof);
    if host_key.is_err() {
        return (Err(PairError::WrongCode), host_key);
    }
    let Message::Confirm { proof } = wire(&Message::Confirm { proof: pairing::confirmation(&host) }) else { panic!() };
    (pairing::check(&phone, &proof), host_key)
}

/// Opens the channel over the wire with the keys each side holds.
fn connect(
    phone_key: &PairedKey,
    host_keys: &[PairedKey],
) -> Result<(channel::Channel, channel::Channel), ChannelError> {
    let (hs, msg) = channel::phone_start(phone_key);
    let Message::Noise { msg: at_host } = wire(&Message::Noise { msg }) else { panic!() };
    let (_, host, msg) = channel::host_accept(host_keys, &at_host)?;
    let Message::Noise { msg: at_phone } = wire(&Message::Noise { msg }) else { panic!() };
    Ok((channel::phone_finish(hs, &at_phone)?, host))
}

#[test]
fn pair_then_type_then_reconnect() {
    let (phone_key, host_key) = pair("042917", "042917");
    let (phone_key, host_key) = (phone_key.unwrap(), host_key.unwrap());
    assert_eq!(phone_key, host_key);

    // Typing "Hi": the phone's name, then Shift+h down/up, i down/up, as one stream of sealed
    // frames, fed to the host in awkward 5-byte pieces.
    let (phone, host) = connect(&phone_key, std::slice::from_ref(&host_key)).unwrap();
    let typed = vec![
        Message::Name { name: "Duo".into() },
        Message::Key { usage: 0x0B, mods: Modifiers::SHIFT, down: true },
        Message::Key { usage: 0x0B, mods: Modifiers::SHIFT, down: false },
        Message::Key { usage: 0x0C, mods: Modifiers::NONE, down: true },
        Message::Key { usage: 0x0C, mods: Modifiers::NONE, down: false },
    ];
    let (_, stream) = typed.iter().fold((phone, Vec::new()), |(ch, mut out), m| {
        let (ch, sealed) = channel::seal(ch, m).unwrap();
        out.extend(protocol::encode(&sealed));
        (ch, out)
    });
    let (_, got, rest) = stream.chunks(5).fold((host, Vec::new(), Vec::new()), |(mut ch, mut got, mut buf), piece| {
        buf.extend_from_slice(piece);
        let (got_now, rest) = frames(&buf);
        for f in got_now {
            let Message::Sealed { bytes } = f else { panic!("only sealed frames after the handshake") };
            let (next, msg) = channel::open(ch, &bytes).unwrap();
            ch = next;
            got.push(msg);
        }
        (ch, got, rest)
    });
    assert_eq!(got, typed);
    assert!(rest.is_empty());

    // Later: a new connection with the kept key, no code needed.
    assert!(connect(&phone_key, &[PairedKey::from_bytes([0; 32]), host_key]).is_ok());
}

#[test]
fn a_wrong_code_pairs_nothing() {
    let (phone, host) = pair("042917", "111111");
    assert_eq!(host, Err(PairError::WrongCode));
    assert_eq!(phone, Err(PairError::WrongCode));
}

#[test]
fn an_unpaired_peer_can_not_connect_read_or_forge() {
    // Ported in spirit from Duo Keys (`anUnpairedPeerCantReadOrForgeEvents`).
    let (key, _) = pair("123456", "123456");
    let key = key.unwrap();
    let stranger = PairedKey::from_bytes([0x66; 32]);

    // Can't connect.
    assert_eq!(connect(&stranger, std::slice::from_ref(&key)).unwrap_err(), ChannelError::Handshake);

    // Can't read: what crosses the wire doesn't contain the frame that was sealed.
    let (phone, host) = connect(&key, std::slice::from_ref(&key)).unwrap();
    let a = Message::Key { usage: 0x04, mods: Modifiers::NONE, down: true };
    let (_, sealed) = channel::seal(phone, &a).unwrap();
    let on_the_wire = protocol::encode(&sealed);
    let plain = protocol::encode(&a);
    assert!(!on_the_wire.windows(plain.len()).any(|w| w == plain.as_slice()));

    // Can't forge: made-up sealed bytes don't open, and an event sent in the clear is dropped.
    assert_eq!(channel::open(host, &[0x42; 21]).unwrap_err(), ChannelError::Open);
    assert!(!privacy::accept_in_the_clear(&wire(&a)));
}
