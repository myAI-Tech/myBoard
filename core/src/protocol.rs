//! The wire protocol: what goes between the phone and the host, as bytes.
//!
//! ## Frames
//!
//! Every message is one frame:
//!
//! ```text
//! +----------------+--------+----------------+
//! | length: u16 BE |  kind  |      body      |
//! +----------------+--------+----------------+
//!   counts kind + body
//! ```
//!
//! All numbers are big-endian. Floats are IEEE-754 `f32`.
//!
//! | kind | message   | body                                                              |
//! |------|-----------|-------------------------------------------------------------------|
//! | 0x01 | `Hello`   | `"MB"`, version u8, nonce (16 bytes), name length u8, name UTF-8 (<=64 bytes) |
//! | 0x02 | `Key`     | HID usage u16, modifiers u8, down u8 (1 down / 0 up)              |
//! | 0x03 | `Pointer` | dx f32, dy f32 (points, +y down)                                  |
//! | 0x04 | `Button`  | button u8 (0 left, 1 right, 2 middle), down u8                    |
//! | 0x05 | `Scroll`  | dx f32, dy f32 (+dy scrolls content up, like natural scrolling)   |
//! | 0x06 | `Ping`    | empty                                                             |
//!
//! ## Versions
//!
//! The phone's first frame is `Hello`, carrying [`VERSION`]. The host answers only a version it
//! speaks ([`check_version`]); anything else ends the connection with a clear reason. Every
//! later change to a body bumps [`VERSION`]. A frame of a kind this side doesn't know decodes
//! to [`DecodeError::UnknownKind`] and is skipped, so new kinds can be added without breaking.
//!
//! Decoding never trusts the bytes: wrong lengths, unknown modifier bits, non-finite floats and
//! bad UTF-8 are all errors, never panics.
//!
//! Encryption (wrapping these frames once paired) comes in a later milestone; see
//! [`crate::pairing`] for the key it will use.

use crate::keys::Modifiers;

/// The protocol version this build speaks.
pub const VERSION: u8 = 1;
/// The first two bytes of a `Hello` body: "MB" for myBoard.
pub const MAGIC: [u8; 2] = *b"MB";
/// Bytes in a `Hello` nonce.
pub const NONCE_LEN: usize = 16;
/// The longest device name a `Hello` carries, in bytes.
pub const MAX_NAME: usize = 64;

/// Frame kinds.
pub mod kind {
    pub const HELLO: u8 = 0x01;
    pub const KEY: u8 = 0x02;
    pub const POINTER: u8 = 0x03;
    pub const BUTTON: u8 = 0x04;
    pub const SCROLL: u8 = 0x05;
    pub const PING: u8 = 0x06;
}

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl MouseButton {
    pub fn to_byte(self) -> u8 {
        match self {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
        }
    }
    pub fn from_byte(b: u8) -> Option<MouseButton> {
        match b {
            0 => Some(MouseButton::Left),
            1 => Some(MouseButton::Right),
            2 => Some(MouseButton::Middle),
            _ => None,
        }
    }
}

/// One message.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The phone introduces itself: the protocol version, a fresh random nonce (for pairing),
    /// and a name to show on the host.
    Hello { version: u8, nonce: [u8; NONCE_LEN], name: String },
    /// A key went down or up: its USB HID usage (page 0x07) and the modifiers held.
    Key { usage: u16, mods: Modifiers, down: bool },
    /// Move the pointer by (dx, dy) points.
    Pointer { dx: f32, dy: f32 },
    /// A mouse button went down or up.
    Button { button: MouseButton, down: bool },
    /// Scroll by (dx, dy) points.
    Scroll { dx: f32, dy: f32 },
    /// Keeps the link alive; does nothing.
    Ping,
}

/// Why some bytes aren't a valid frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    #[error("frame shorter than its header")]
    Short,
    #[error("frame length field doesn't match its bytes")]
    Length,
    #[error("unknown frame kind {0:#04x}")]
    UnknownKind(u8),
    #[error("malformed body for frame kind {0:#04x}")]
    BadBody(u8),
    #[error("hello without the myBoard magic")]
    BadMagic,
}

/// Why a peer's version was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("peer speaks protocol version {theirs}; this build speaks {ours}")]
pub struct VersionError {
    pub theirs: u8,
    pub ours: u8,
}

/// Accepts a peer's `Hello` version, or says why not.
pub fn check_version(theirs: u8) -> Result<(), VersionError> {
    if theirs == VERSION { Ok(()) } else { Err(VersionError { theirs, ours: VERSION }) }
}

/// A message as one whole frame of bytes.
pub fn encode(msg: &Message) -> Vec<u8> {
    let (k, body) = encode_body(msg);
    let len = u16::try_from(body.len() + 1).expect("every body is far below 64 KiB");
    [len.to_be_bytes().as_slice(), &[k], &body].concat()
}

fn encode_body(msg: &Message) -> (u8, Vec<u8>) {
    let pair = |a: f32, b: f32| [a.to_be_bytes(), b.to_be_bytes()].concat();
    match msg {
        Message::Hello { version, nonce, name } => {
            let name = clip_utf8(name, MAX_NAME);
            (kind::HELLO, [&MAGIC[..], &[*version], nonce, &[name.len() as u8], name.as_bytes()].concat())
        }
        Message::Key { usage, mods, down } => {
            (kind::KEY, [&usage.to_be_bytes()[..], &[mods.bits(), u8::from(*down)]].concat())
        }
        Message::Pointer { dx, dy } => (kind::POINTER, pair(*dx, *dy)),
        Message::Button { button, down } => (kind::BUTTON, vec![button.to_byte(), u8::from(*down)]),
        Message::Scroll { dx, dy } => (kind::SCROLL, pair(*dx, *dy)),
        Message::Ping => (kind::PING, vec![]),
    }
}

/// The longest prefix of `s` that's at most `max` bytes and still valid UTF-8.
fn clip_utf8(s: &str, max: usize) -> &str {
    let end = (0..=max.min(s.len())).rev().find(|&i| s.is_char_boundary(i)).unwrap_or(0);
    &s[..end]
}

/// Reads exactly one whole frame.
pub fn decode(frame: &[u8]) -> Result<Message, DecodeError> {
    let (len, rest) = frame.split_first_chunk::<2>().ok_or(DecodeError::Short)?;
    if usize::from(u16::from_be_bytes(*len)) != rest.len() {
        return Err(DecodeError::Length);
    }
    let (&k, body) = rest.split_first().ok_or(DecodeError::Length)?;
    decode_body(k, body)
}

fn decode_body(k: u8, body: &[u8]) -> Result<Message, DecodeError> {
    let bad = DecodeError::BadBody(k);
    let flag = |b: u8| match b {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(bad),
    };
    // Two finite f32s, as in Pointer and Scroll.
    let floats = |body: &[u8]| -> Result<(f32, f32), DecodeError> {
        let b: [u8; 8] = body.try_into().map_err(|_| bad)?;
        let (x, y) = (f32::from_be_bytes([b[0], b[1], b[2], b[3]]), f32::from_be_bytes([b[4], b[5], b[6], b[7]]));
        if x.is_finite() && y.is_finite() { Ok((x, y)) } else { Err(bad) }
    };

    match k {
        kind::HELLO => {
            let (magic, b) = body.split_first_chunk::<2>().ok_or(bad)?;
            if *magic != MAGIC {
                return Err(DecodeError::BadMagic);
            }
            let (&version, b) = b.split_first().ok_or(bad)?;
            let (nonce, b) = b.split_first_chunk::<NONCE_LEN>().ok_or(bad)?;
            let (&n, name) = b.split_first().ok_or(bad)?;
            if name.len() != usize::from(n) || name.len() > MAX_NAME {
                return Err(bad);
            }
            let name = std::str::from_utf8(name).map_err(|_| bad)?.to_string();
            Ok(Message::Hello { version, nonce: *nonce, name })
        }
        kind::KEY => {
            let [hi, lo, m, d]: [u8; 4] = body.try_into().map_err(|_| bad)?;
            let mods = Modifiers::from_bits(m).ok_or(bad)?;
            Ok(Message::Key { usage: u16::from_be_bytes([hi, lo]), mods, down: flag(d)? })
        }
        kind::POINTER => floats(body).map(|(dx, dy)| Message::Pointer { dx, dy }),
        kind::BUTTON => {
            let [b, d]: [u8; 2] = body.try_into().map_err(|_| bad)?;
            Ok(Message::Button { button: MouseButton::from_byte(b).ok_or(bad)?, down: flag(d)? })
        }
        kind::SCROLL => floats(body).map(|(dx, dy)| Message::Scroll { dx, dy }),
        kind::PING if body.is_empty() => Ok(Message::Ping),
        kind::PING => Err(bad),
        other => Err(DecodeError::UnknownKind(other)),
    }
}

/// Splits a byte stream into whole frames (decoded) and the bytes left over for next time. A
/// stream (TCP) hands data over in arbitrary pieces: keep the rest, append the next piece, call
/// again.
pub fn split(buffer: &[u8]) -> (Vec<Result<Message, DecodeError>>, &[u8]) {
    // An iterator that takes one whole frame off the front each step, until none is left.
    let mut rest = buffer;
    let frames = std::iter::from_fn(|| {
        let (frame, tail) = rest.split_at(frame_len(rest)?);
        rest = tail;
        Some(decode(frame))
    })
    .collect();
    (frames, rest)
}

/// The length of the whole frame at the front of `buffer`, once all of it has arrived.
fn frame_len(buffer: &[u8]) -> Option<usize> {
    let (len, _) = buffer.split_first_chunk::<2>()?;
    let n = 2 + usize::from(u16::from_be_bytes(*len));
    (buffer.len() >= n).then_some(n)
}
