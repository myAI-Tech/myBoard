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
//! | 0x01 | `Hello`   | `"MB"`, version u8                                                  |
//! | 0x02 | `Key`     | HID usage u16, modifiers u8, down u8 (1 down / 0 up)              |
//! | 0x03 | `Pointer` | dx f32, dy f32 (points, +y down)                                  |
//! | 0x04 | `Button`  | button u8 (0 left, 1 right, 2 middle), down u8                    |
//! | 0x05 | `Scroll`  | dx f32, dy f32 (+dy scrolls content up, like natural scrolling)   |
//! | 0x06 | `Ping`    | empty                                                             |
//! | 0x07 | `Name`    | the phone's name, UTF-8 (<= 64 bytes); sent sealed                |
//! | 0x08 | `Pair`    | a SPAKE2 message (1 to 64 bytes)                                  |
//! | 0x09 | `Confirm` | a pairing confirmation (32 bytes)                                 |
//! | 0x0A | `Noise`   | a Noise handshake message (1 to 128 bytes)                        |
//! | 0x0B | `Sealed`  | another whole frame, encrypted, plus a 16-byte tag (1 to 256 bytes) |
//! | 0x0C | `Swipe`   | fingers u8 (2 to 5), direction u8 (0 left, 1 right, 2 up, 3 down)   |
//! | 0x0D | `Media`   | key u8: one press of a media key ([`MediaKey`]: volume, brightness, …) |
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
//! ## Two layers
//!
//! Only the handshake travels in the clear: `Hello`, then either pairing (`Pair`, `Confirm`)
//! or straight to the encrypted channel (`Noise`). After that, every frame is `Sealed`, and
//! everything you type or point (`Key`, `Pointer`, `Button`, `Scroll`, `Swipe`, `Media`, `Ping`, and the phone's
//! `Name`) travels only inside one. [`Message::travels_sealed`] says which layer a message
//! belongs to; a host drops any event that arrives in the clear, and [`crate::channel::open`]
//! refuses handshake frames inside a seal.
//!
//! Version 2 (this one) added the encrypted channel: `Hello` lost its nonce and name, and the
//! name moved into the sealed `Name` frame. It isn't compatible with the Duo Keys prototype.
//! `Swipe` (0x0C) is a new kind, not a changed body, so it didn't need a new version: a host
//! that doesn't know it skips it.

use crate::keys::Modifiers;

/// The protocol version this build speaks.
pub const VERSION: u8 = 2;
/// The first two bytes of a `Hello` body: "MB" for myBoard.
pub const MAGIC: [u8; 2] = *b"MB";
/// The longest device name a `Name` frame carries, in bytes.
pub const MAX_NAME: usize = 64;

/// Frame kinds.
pub mod kind {
    pub const HELLO: u8 = 0x01;
    pub const KEY: u8 = 0x02;
    pub const POINTER: u8 = 0x03;
    pub const BUTTON: u8 = 0x04;
    pub const SCROLL: u8 = 0x05;
    pub const PING: u8 = 0x06;
    pub const NAME: u8 = 0x07;
    pub const PAIR: u8 = 0x08;
    pub const CONFIRM: u8 = 0x09;
    pub const NOISE: u8 = 0x0A;
    pub const SEALED: u8 = 0x0B;
    pub const SWIPE: u8 = 0x0C;
    pub const MEDIA: u8 = 0x0D;
}

/// The longest SPAKE2 message a `Pair` frame carries (it is 33 bytes today).
pub const MAX_PAIR: usize = 64;
/// The longest Noise handshake message a `Noise` frame carries (48 bytes today).
pub const MAX_NOISE: usize = 128;
/// The longest sealed frame: an inner frame plus the 16-byte tag, with room to spare.
pub const MAX_SEALED: usize = 256;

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

/// Which way a swipe went, as the person sees it (the rear trackpad already mirrors it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    pub fn to_byte(self) -> u8 {
        match self {
            Direction::Left => 0,
            Direction::Right => 1,
            Direction::Up => 2,
            Direction::Down => 3,
        }
    }
    pub fn from_byte(b: u8) -> Option<Direction> {
        match b {
            0 => Some(Direction::Left),
            1 => Some(Direction::Right),
            2 => Some(Direction::Up),
            3 => Some(Direction::Down),
            _ => None,
        }
    }
}

/// A key from a laptop's top row that isn't a keyboard key: volume, brightness, music, and
/// the app launcher. One press each; the host does what its own top row would.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MediaKey {
    VolumeUp,
    VolumeDown,
    Mute,
    BrightnessUp,
    BrightnessDown,
    PlayPause,
    Next,
    Previous,
    /// The grid of apps (Launchpad, or Apps on newer Macs).
    Apps,
}

impl MediaKey {
    /// Every media key, in the order a laptop's top row has them.
    pub const ALL: [MediaKey; 9] = [
        MediaKey::BrightnessDown,
        MediaKey::BrightnessUp,
        MediaKey::Apps,
        MediaKey::Previous,
        MediaKey::PlayPause,
        MediaKey::Next,
        MediaKey::Mute,
        MediaKey::VolumeDown,
        MediaKey::VolumeUp,
    ];

    pub fn to_byte(self) -> u8 {
        match self {
            MediaKey::VolumeUp => 0,
            MediaKey::VolumeDown => 1,
            MediaKey::Mute => 2,
            MediaKey::BrightnessUp => 3,
            MediaKey::BrightnessDown => 4,
            MediaKey::PlayPause => 5,
            MediaKey::Next => 6,
            MediaKey::Previous => 7,
            MediaKey::Apps => 8,
        }
    }
    pub fn from_byte(b: u8) -> Option<MediaKey> {
        MediaKey::ALL.into_iter().find(|k| k.to_byte() == b)
    }
}

/// The fewest and most fingers a `Swipe` can carry.
pub const SWIPE_FINGERS: std::ops::RangeInclusive<u8> = 2..=5;

/// One message.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// The phone's first frame (in the clear): which protocol version it speaks.
    Hello { version: u8 },
    /// A key went down or up: its USB HID usage (page 0x07) and the modifiers held.
    Key { usage: u16, mods: Modifiers, down: bool },
    /// Move the pointer by (dx, dy) points.
    Pointer { dx: f32, dy: f32 },
    /// A mouse button went down or up.
    Button { button: MouseButton, down: bool },
    /// Scroll by (dx, dy) points.
    Scroll { dx: f32, dy: f32 },
    /// A multi-finger swipe (three fingers left, say). The phone says what the fingers did;
    /// each host turns it into its own action (switch desktop, show all windows, ...), because
    /// only the host knows which OS it is.
    Swipe { fingers: u8, direction: Direction },
    /// One press of a media key (volume, brightness, music, the app launcher).
    Media { key: MediaKey },
    /// Keeps the link alive; does nothing.
    Ping,
    /// The phone's name, to show on the host ("Connected to ..."). Sent sealed, first.
    Name { name: String },
    /// A SPAKE2 pairing message (see [`crate::pairing`]).
    Pair { msg: Vec<u8> },
    /// A pairing confirmation (see [`crate::pairing::confirmation`]).
    Confirm { proof: [u8; 32] },
    /// A Noise handshake message (see [`crate::channel`]).
    Noise { msg: Vec<u8> },
    /// An encrypted frame: another whole frame inside, sealed (see [`crate::channel::seal`]).
    Sealed { bytes: Vec<u8> },
}

impl Message {
    /// Whether this message may only travel inside a `Sealed` frame. True for everything you
    /// type or point and for the phone's name; false for the handshake frames.
    pub fn travels_sealed(&self) -> bool {
        match self {
            Message::Key { .. }
            | Message::Pointer { .. }
            | Message::Button { .. }
            | Message::Scroll { .. }
            | Message::Swipe { .. }
            | Message::Media { .. }
            | Message::Ping
            | Message::Name { .. } => true,
            Message::Hello { .. }
            | Message::Pair { .. }
            | Message::Confirm { .. }
            | Message::Noise { .. }
            | Message::Sealed { .. } => false,
        }
    }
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
        Message::Hello { version } => (kind::HELLO, [&MAGIC[..], &[*version]].concat()),
        Message::Key { usage, mods, down } => {
            (kind::KEY, [&usage.to_be_bytes()[..], &[mods.bits(), u8::from(*down)]].concat())
        }
        Message::Pointer { dx, dy } => (kind::POINTER, pair(*dx, *dy)),
        Message::Button { button, down } => (kind::BUTTON, vec![button.to_byte(), u8::from(*down)]),
        Message::Scroll { dx, dy } => (kind::SCROLL, pair(*dx, *dy)),
        // Finger counts outside SWIPE_FINGERS are clamped into it, so decode accepts them.
        Message::Swipe { fingers, direction } => {
            (kind::SWIPE, vec![(*fingers).clamp(*SWIPE_FINGERS.start(), *SWIPE_FINGERS.end()), direction.to_byte()])
        }
        Message::Media { key } => (kind::MEDIA, vec![key.to_byte()]),
        Message::Ping => (kind::PING, vec![]),
        Message::Name { name } => (kind::NAME, clip_utf8(name, MAX_NAME).as_bytes().to_vec()),
        // Variable-length bodies are clipped to their limits, so encode never makes a frame
        // that decode would refuse.
        Message::Pair { msg } => (kind::PAIR, clip(msg, MAX_PAIR)),
        Message::Confirm { proof } => (kind::CONFIRM, proof.to_vec()),
        Message::Noise { msg } => (kind::NOISE, clip(msg, MAX_NOISE)),
        Message::Sealed { bytes } => (kind::SEALED, clip(bytes, MAX_SEALED)),
    }
}

/// At most the first `max` bytes.
fn clip(bytes: &[u8], max: usize) -> Vec<u8> {
    bytes[..bytes.len().min(max)].to_vec()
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
            let [version]: [u8; 1] = b.try_into().map_err(|_| bad)?;
            Ok(Message::Hello { version })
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
        kind::SWIPE => {
            let [f, d]: [u8; 2] = body.try_into().map_err(|_| bad)?;
            if !SWIPE_FINGERS.contains(&f) {
                return Err(bad);
            }
            Ok(Message::Swipe { fingers: f, direction: Direction::from_byte(d).ok_or(bad)? })
        }
        kind::MEDIA => {
            let [b]: [u8; 1] = body.try_into().map_err(|_| bad)?;
            Ok(Message::Media { key: MediaKey::from_byte(b).ok_or(bad)? })
        }
        kind::PING if body.is_empty() => Ok(Message::Ping),
        kind::PING => Err(bad),
        kind::NAME if body.len() <= MAX_NAME => {
            Ok(Message::Name { name: std::str::from_utf8(body).map_err(|_| bad)?.to_string() })
        }
        kind::PAIR if (1..=MAX_PAIR).contains(&body.len()) => Ok(Message::Pair { msg: body.to_vec() }),
        kind::CONFIRM => Ok(Message::Confirm { proof: body.try_into().map_err(|_| bad)? }),
        kind::NOISE if (1..=MAX_NOISE).contains(&body.len()) => Ok(Message::Noise { msg: body.to_vec() }),
        kind::SEALED if (1..=MAX_SEALED).contains(&body.len()) => Ok(Message::Sealed { bytes: body.to_vec() }),
        kind::NAME | kind::PAIR | kind::NOISE | kind::SEALED => Err(bad),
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
