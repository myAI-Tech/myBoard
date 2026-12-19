//! The wire protocol: golden byte vectors (the exact bytes each message must be, so the
//! Swift/Kotlin/C# apps can be checked against the same numbers), round trips, streaming, and
//! junk. Pairing and the encrypted channel over the wire are in `link.rs`.

use myboard_core::keys::Modifiers;
use myboard_core::protocol::{self, DecodeError, Direction, MediaKey, Message, MouseButton};

/// Every message and the exact bytes it encodes to.
fn golden() -> Vec<(Message, Vec<u8>)> {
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
        // Three fingers swiped up: len 3, kind 0x0C, fingers 3, direction 2 (up).
        (Message::Swipe { fingers: 3, direction: Direction::Up }, vec![0x00, 0x03, 0x0C, 0x03, 0x02]),
        // Volume up: len 2, kind 0x0D, key 0.
        (Message::Media { key: MediaKey::VolumeUp }, vec![0x00, 0x02, 0x0D, 0x00]),
        // Hello v2: len 4, kind 1, "MB", 2.
        (Message::Hello { version: 2 }, vec![0x00, 0x04, 0x01, b'M', b'B', 0x02]),
        // Name "Duo": len 4, kind 7, "Duo".
        (Message::Name { name: "Duo".into() }, vec![0x00, 0x04, 0x07, b'D', b'u', b'o']),
        // Pair with a 3-byte message (real ones are 33): len 4, kind 8.
        (Message::Pair { msg: vec![0x41, 0xAA, 0xBB] }, vec![0x00, 0x04, 0x08, 0x41, 0xAA, 0xBB]),
        // Confirm: len 33, kind 9, 32 bytes.
        (Message::Confirm { proof: [0x5A; 32] }, [&[0x00, 0x21, 0x09][..], &[0x5A; 32]].concat()),
        // Noise and Sealed carry their bytes as they are: kinds 0x0A and 0x0B.
        (Message::Noise { msg: vec![1, 2] }, vec![0x00, 0x03, 0x0A, 0x01, 0x02]),
        (Message::Sealed { bytes: vec![9; 17] }, [&[0x00, 0x12, 0x0B][..], &[9; 17]].concat()),
    ]
}

#[test]
fn an_unknown_media_key_is_refused() {
    assert_eq!(protocol::decode(&[0x00, 0x02, 0x0D, 0x09]), Err(DecodeError::BadBody(0x0D)));
    assert_eq!(protocol::decode(&[0x00, 0x03, 0x0D, 0x00, 0x00]), Err(DecodeError::BadBody(0x0D)));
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
        Message::Hello { version: protocol::VERSION },
        Message::Name { name: "Sean’s phone ✨".into() },
        Message::Sealed { bytes: vec![0xAB; protocol::MAX_SEALED] },
        Message::Swipe { fingers: 2, direction: Direction::Left },
        Message::Swipe { fingers: 5, direction: Direction::Down },
    ]
    .into_iter()
    .chain(MediaKey::ALL.map(|key| Message::Media { key }));
    for msg in golden().into_iter().map(|(m, _)| m).chain(more) {
        assert_eq!(protocol::decode(&protocol::encode(&msg)), Ok(msg.clone()));
    }
}

#[test]
fn a_long_name_is_clipped_on_a_character_boundary() {
    let long = "é".repeat(40); // 80 bytes
    let bytes = protocol::encode(&Message::Name { name: long });
    match protocol::decode(&bytes) {
        Ok(Message::Name { name }) => assert_eq!(name, "é".repeat(32)),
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
    assert_eq!(protocol::decode(&[0x00, 0x01, 0x7E]), Err(UnknownKind(0x7E)));
    assert_eq!(protocol::decode(&[0x00, 0x05, 0x01, b'M', b'B', 0x02, 0x00]), Err(BadBody(0x01))); // hello too long
    assert_eq!(protocol::decode(&[0x00, 0x01, 0x08]), Err(BadBody(0x08))); // empty pair
    assert_eq!(protocol::decode(&[0x00, 0x02, 0x09, 0x00]), Err(BadBody(0x09))); // short confirm
    assert_eq!(protocol::decode(&[0x00, 0x01, 0x0B]), Err(BadBody(0x0B))); // empty seal
    let huge_seal = [&[0x01, 0x02, 0x0B][..], &[0; 0x101]].concat();
    assert_eq!(protocol::decode(&huge_seal), Err(BadBody(0x0B)));
    assert_eq!(protocol::decode(&[0x00, 0x03, 0x07, 0xC3, 0x28]), Err(BadBody(0x07))); // name not UTF-8
    assert_eq!(protocol::decode(&[0x00, 0x02, 0x06, 0x00]), Err(BadBody(0x06))); // ping with a body
    assert_eq!(protocol::decode(&[0x00, 0x03, 0x0C, 0x01, 0x00]), Err(BadBody(0x0C))); // one-finger swipe
    assert_eq!(protocol::decode(&[0x00, 0x03, 0x0C, 0x03, 0x04]), Err(BadBody(0x0C))); // no such direction
    assert_eq!(protocol::decode(&[0x00, 0x05, 0x02, 0x00, 0x04, 0x10, 0x01]), Err(BadBody(0x02))); // unknown mod bit
    assert_eq!(protocol::decode(&[0x00, 0x05, 0x02, 0x00, 0x04, 0x00, 0x02]), Err(BadBody(0x02))); // down = 2
    let nan = [&[0x00, 0x09, 0x03][..], &f32::NAN.to_be_bytes(), &0f32.to_be_bytes()].concat();
    assert_eq!(protocol::decode(&nan), Err(BadBody(0x03)));
    let mut wrong_magic = protocol::encode(&Message::Hello { version: 2 });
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
    assert_eq!(e.to_string(), "peer speaks protocol version 9; this build speaks 2");
}

#[test]
fn encode_clips_to_what_decode_accepts() {
    let big = Message::Sealed { bytes: vec![1; 1000] };
    assert_eq!(protocol::decode(&protocol::encode(&big)), Ok(Message::Sealed { bytes: vec![1; protocol::MAX_SEALED] }));
}

#[test]
fn a_swipe_with_too_many_fingers_is_clamped_not_refused() {
    let ten = Message::Swipe { fingers: 10, direction: Direction::Right };
    assert_eq!(
        protocol::decode(&protocol::encode(&ten)),
        Ok(Message::Swipe { fingers: 5, direction: Direction::Right })
    );
}
