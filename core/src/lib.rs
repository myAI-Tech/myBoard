//! # myboard-core
//!
//! Everything in myBoard that isn't drawing pixels or posting OS key events, as pure functions
//! over plain data, so every app (iPhone, iPad, Duo, the Mac/Windows/Linux hosts) shares one
//! tested implementation.
//!
//! | module       | what it does                                                         |
//! |--------------|----------------------------------------------------------------------|
//! | [`keys`]     | every key: its name in board files, HID usage, what it types         |
//! | [`geometry`] | points, sizes, rectangles                                            |
//! | [`dsl`]      | reads board files (`style/boards/*.toml`) into [`dsl::Board`]        |
//! | [`theme`]    | reads theme files (`style/themes/*.toml`) into [`theme::Theme`]      |
//! | [`reach`]    | which characters a board can type                                    |
//! | [`layout`]   | (board, screen, reserved areas) -> a rectangle per key               |
//! | [`arrange`]  | your own arrangement: move, resize, split or join, trackpad areas    |
//! | [`tiles`]    | the free glass round the keys: trackpad, Touch Bar, gesture buttons |
//! | [`handles`]  | hold G+H or 1+0 and drag: split or resize the board from the keys    |
//! | [`face`]     | what each key's cap shows right now (layer, Shift)                   |
//! | [`input`]    | the touch reducer: (state, touch) -> (new state, messages to send)   |
//! | [`rearpad`]  | the open Duo's back screen as a trackpad: taps, scrolls, swipes      |
//! | [`gestures`] | reads `style/gestures.toml`: what each two-handed spread does        |
//! | [`glide`]    | swipe typing: a slide across the letters -> the word, on the device  |
//! | [`hid`]      | Bluetooth mode: the same events as a plain keyboard and mouse send them |
//! | [`protocol`] | the wire format between phone and host, as bytes                     |
//! | [`pairing`]  | 6-digit code -> a strong key both ends keep (SPAKE2)                 |
//! | [`pairlink`] | the link in the computer's QR code: code, name, addresses           |
//! | [`channel`]  | the encrypted link on that key (Noise handshake, sealed frames)      |
//! | [`privacy`]  | local-network check, log redaction, what may arrive unencrypted      |
//! | [`session`]  | one whole connection, phone side and host side, as state machines    |
//!
//! ## A note on style (for readers new to Rust)
//!
//! Nothing here keeps hidden state or does I/O. Each module is data types plus functions that
//! take values and return new values. Where a function body uses `let mut`, the mutation is
//! local to that call: callers only ever see inputs go in and results come out.

pub mod arrange;
pub mod bubbles;
pub mod channel;
pub mod dsl;
pub mod face;
pub mod geometry;
pub mod gestures;
pub mod glide;
pub mod handles;
pub mod hid;
pub mod holds;
pub mod input;
pub mod keys;
pub mod layout;
pub mod pairing;
pub mod pairlink;
pub mod privacy;
pub mod protocol;
pub mod reach;
pub mod rearpad;
pub mod session;
pub mod theme;
pub mod tiles;

/// The style files that ship with myBoard, built into the library so apps and tests can load
/// them without touching the file system.
pub mod builtin {
    /// Every board file in `style/boards/` (except the index).
    pub const BOARDS: &[&str] = &[
        include_str!("../../style/boards/split.toml"),
        include_str!("../../style/boards/duo-closed.toml"),
        include_str!("../../style/boards/duo-thumbs.toml"),
        include_str!("../../style/boards/iphone-landscape.toml"),
    ];
    /// `style/boards/index.toml`: which board each posture uses.
    pub const INDEX: &str = include_str!("../../style/boards/index.toml");
    /// `style/themes/default.toml`: the default look.
    pub const THEME: &str = include_str!("../../style/themes/default.toml");
    /// `style/gestures.toml`: what each two-handed spread on the back does.
    pub const GESTURES: &str = include_str!("../../style/gestures.toml");
}
