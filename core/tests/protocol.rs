//! The wire protocol and pairing: golden byte vectors (the exact bytes each message must be, so
//! the Swift/Kotlin/C# apps can be checked against the same numbers), round trips, streaming,
//! and junk.

use myboard_core::keys::Modifiers;
use myboard_core::pairing::{self, PairingCode, Role};
use myboard_core::protocol::{self, DecodeError, Message, MouseButton};

/// Every message and the exact bytes it encodes to.
fn golden() -> Vec<(Message, Vec<u8>)> {
    let nonce: [u8; 16] = std::array::from_fn(|i| i as u8);
    vec![
        // Key down `a` (HID 0x04) with Shift: len 5, kind 2, usage 0x0004, mods 0x02, down 1.
        (
            Message::Key { usage: 0x04, mods: Modifiers::SHIFT, down: true },
            vec![0x00, 0x05, 0x02, 0x00, 0x04, 0x02, 0x01],
        ),
        // Key up Cmd (HID 0xE3), nothing held.
        (
            Message::Key { usage: 0xE3, mods: Modifiers::NONE, down: false },
            vec![0x00, 0x05, 0x02, 0x00, 0xE3, 0x00, 0x00],
        ),
        // Pointer (-2, 300): f32 -2.0 = C0000000, 300.0 = 43960000.
        (
            Message::Pointer { dx: -2.0, dy: 300.0 },
            vec![0x00, 0x09, 0x03, 0xC0, 0x00, 0x00, 0x00, 0x43, 0x96, 0x00, 0x00],
        ),
        // Right button down.
        (Message::Button { button: MouseButton::Right, down: true }, vec![0x00, 0x03, 0x04, 0x01, 0x01]),
        // Scroll (0, -40): -40.0 = C2200000.
        (
            Message::Scroll { dx: 0.0, dy: -40.0 },
            vec![0x00, 0x09, 0x05, 0x00, 0x00, 0x00, 0x00, 0xC2, 0x20, 0x00, 0x00],
        ),
        (Message::Ping, vec![0x00, 0x01, 0x06]),
        // Hello v1, nonce 00..0f, name "Duo": len 24, kind 1, "MB", 1, nonce, 3, "Duo".
        (
            Message::Hello { version: 1, nonce, name: "Duo".into() },
            [&[0x00, 0x18, 0x01, b'M', b'B', 0x01][..], &nonce, &[0x03, b'D', b'u', b'o']].concat(),
        ),
    ]
}

#[test]
fn messages_encode_to_the_golden_bytes() {
    for (msg, bytes) in golden() {
        assert_eq!(protocol::encode(&msg), bytes, "{msg:?}");
    }
}

#[test]
fn golden_bytes_decode_back() {
    for (msg, bytes) in golden() {
        assert_eq!(protocol::decode(&bytes), Ok(msg));
    }
}

#[test]
fn every_message_round_trips() {
    let more = [
        Message::Key { usage: 0x04, mods: Modifiers::SHIFT | Modifiers::COMMAND, down: true },
        Message::Pointer { dx: -3.5, dy: 12.25 },
        Message::Button { button: MouseButton::Middle, down: false },
        Message::Hello { version: protocol::VERSION, nonce: [0xAB; 16], name: "Sean’s phone ✨".into() },
    ];
    for msg in golden().into_iter().map(|(m, _)| m).chain(more) {
        assert_eq!(protocol::decode(&protocol::encode(&msg)), Ok(msg.clone()));
    }
}

#[test]
fn a_long_name_is_clipped_on_a_character_boundary() {
    let long = "é".repeat(40); // 80 bytes
    let bytes = protocol::encode(&Message::Hello { version: 1, nonce: [0; 16], name: long });
    match protocol::decode(&bytes) {
        Ok(Message::Hello { name, .. }) => assert_eq!(name, "é".repeat(32)),
        other => panic!("{other:?}"),
    }
}

#[test]
fn frames_split_across_arbitrary_chunks() {
    // Ported: feed the stream one byte at a time; every message comes out once, in order.
    let msgs: Vec<Message> = golden().into_iter().map(|(m, _)| m).collect();
    let stream: Vec<u8> = msgs.iter().flat_map(protocol::encode).collect();
    let (got, rest) = stream.iter().fold((Vec::new(), Vec::new()), |(mut got, mut buffer), &b| {
        buffer.push(b);
        let (frames, rest) = protocol::split(&buffer);
        got.extend(frames.into_iter().map(Result::unwrap));
        (got, rest.to_vec())
    });
    assert_eq!(got, msgs);
    assert!(rest.is_empty());
}

#[test]
fn junk_is_rejected_never_panics() {
    use DecodeError::*;
    assert_eq!(protocol::decode(&[]), Err(Short));
    assert_eq!(protocol::decode(&[0x00, 0x05, 0x02, 0x00]), Err(Length));
    assert_eq!(protocol::decode(&[0x00, 0x01, 0x09]), Err(UnknownKind(0x09)));
    assert_eq!(protocol::decode(&[0x00, 0x02, 0x06, 0x00]), Err(BadBody(0x06))); // ping with a body
    assert_eq!(protocol::decode(&[0x00, 0x05, 0x02, 0x00, 0x04, 0x10, 0x01]), Err(BadBody(0x02))); // unknown mod bit
    assert_eq!(protocol::decode(&[0x00, 0x05, 0x02, 0x00, 0x04, 0x00, 0x02]), Err(BadBody(0x02))); // down = 2
    let nan = [&[0x00, 0x09, 0x03][..], &f32::NAN.to_be_bytes(), &0f32.to_be_bytes()].concat();
    assert_eq!(protocol::decode(&nan), Err(BadBody(0x03)));
    let mut wrong_magic = protocol::encode(&Message::Hello { version: 1, nonce: [0; 16], name: String::new() });
    wrong_magic[3] = b'X';
    assert_eq!(protocol::decode(&wrong_magic), Err(BadMagic));
    // Every prefix of every golden frame, and every single-byte change, decodes without a panic.
    for (_, bytes) in golden() {
        for n in 0..bytes.len() {
            let _ = protocol::decode(&bytes[..n]);
            let mut b = bytes.clone();
            b[n] ^= 0xFF;
            let _ = protocol::decode(&b);
        }
    }
}

#[test]
fn an_unknown_kind_in_a_stream_is_skipped_not_fatal() {
    let stream =
        [protocol::encode(&Message::Ping), vec![0x00, 0x02, 0x7F, 0xAA], protocol::encode(&Message::Ping)].concat();
    let (frames, rest) = protocol::split(&stream);
    assert_eq!(frames, vec![Ok(Message::Ping), Err(DecodeError::UnknownKind(0x7F)), Ok(Message::Ping)]);
    assert!(rest.is_empty());
}

#[test]
fn versions_must_match() {
    assert!(protocol::check_version(protocol::VERSION).is_ok());
    let e = protocol::check_version(9).unwrap_err();
    assert_eq!(e.to_string(), "peer speaks protocol version 9; this build speaks 1");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn pairing_matches_the_reference_vectors() {
    // Reference values computed independently with Python's standard library (hmac, hashlib):
    // HKDF-SHA256(ikm = "123456", salt = 01*16 || 02*16, info = "myboard pairing v1").
    let (c, s) = ([0x01; 16], [0x02; 16]);
    let psk = pairing::derive_psk(PairingCode::parse("123456").unwrap(), &c, &s);
    assert_eq!(hex(psk.as_bytes()), "bd2302a751c27a33df5c43cf13a951a14c8717fb4493e022912794ee63dd38ed");
    assert_eq!(
        hex(&pairing::proof(&psk, Role::Phone, &c, &s)),
        "46e1c88beb6c28b8129fee67d6cd14c2efe48189d71090490d6b554eb54569c0"
    );
    assert_eq!(
        hex(&pairing::proof(&psk, Role::Host, &c, &s)),
        "5d02779c13056a4bd42395a2d1464d57578a03648448a523a0c9fb7bb8a5585e"
    );
}

#[test]
fn a_full_handshake_over_the_wire() {
    // The phone says hello with its nonce; both ends derive the key from the code; each proof
    // checks out on the other side.
    let client = [7u8; 16];
    let hello =
        protocol::decode(&protocol::encode(&Message::Hello { version: 1, nonce: client, name: "Duo".into() })).unwrap();
    let Message::Hello { nonce, version, .. } = hello else { panic!() };
    assert!(protocol::check_version(version).is_ok());
    let server = [9u8; 16];
    let code = PairingCode::parse("042917").unwrap();
    let (phone_key, host_key) =
        (pairing::derive_psk(code, &client, &server), pairing::derive_psk(code, &nonce, &server));
    assert!(pairing::verify(
        &pairing::proof(&phone_key, Role::Phone, &client, &server),
        &host_key,
        Role::Phone,
        &nonce,
        &server
    ));
    assert!(pairing::verify(
        &pairing::proof(&host_key, Role::Host, &nonce, &server),
        &phone_key,
        Role::Host,
        &client,
        &server
    ));
}
