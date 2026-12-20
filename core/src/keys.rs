//! Every key myBoard knows: its name in board files, its USB HID usage code, and what it types
//! on a US layout with and without Shift.
//!
//! HID usage codes (USB HID usage page 0x07, "Keyboard/Keypad") are the neutral numbers both
//! ends agree on whatever the host's keyboard layout: the phone sends them, each host turns them
//! into its own key codes (see [`mac_virtual_key`] for the Mac's).
//!
//! Ported from Duo Keys' `Keys.swift`.

use std::ops::BitOr;

/// One key. A small `Copy` tag; everything else about it comes from [`KeyId::facts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KeyId {
    Esc,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
    Digit5,
    Digit6,
    Digit7,
    Digit8,
    Digit9,
    Digit0,
    Backspace,
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    Tab,
    /// Switches the Sym layer (punctuation through letter keys). Sends nothing itself.
    Sym,
    /// Switches the Num layer (digits through letter keys, for boards with no number row).
    Num,
    Shift,
    Ctrl,
    Alt,
    AltRight,
    Cmd,
    Space,
    Enter,
    Left,
    Right,
    Up,
    Down,
    Grave,
    Minus,
    Equal,
    BracketLeft,
    BracketRight,
    Backslash,
    Semicolon,
    Quote,
    Comma,
    Period,
    Slash,
    /// The function keys, for the Touch Bar strip (`tiles.rs`).
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

/// The facts about one key: one row of the table in [`KeyId::facts`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyFacts {
    /// Its name in board files (`"a"`, `"1"`, `"backspace"`, `"bracket_left"`).
    pub name: &'static str,
    /// Its USB HID usage code; `None` for the layer keys, which only switch layers.
    pub usage: Option<u16>,
    /// The character it types on its own, if it types one.
    pub plain: Option<char>,
    /// The character it types with Shift.
    pub shifted: Option<char>,
}

// Three small constructors so the table below reads as a table.
const fn typing(name: &'static str, usage: u16, plain: char, shifted: char) -> KeyFacts {
    KeyFacts { name, usage: Some(usage), plain: Some(plain), shifted: Some(shifted) }
}
const fn control(name: &'static str, usage: u16) -> KeyFacts {
    KeyFacts { name, usage: Some(usage), plain: None, shifted: None }
}
const fn layer(name: &'static str) -> KeyFacts {
    KeyFacts { name, usage: None, plain: None, shifted: None }
}

/// Every key, in a fixed order (for lookups and tests).
#[rustfmt::skip]
pub const ALL: &[KeyId] = {
    use KeyId::*;
    &[
        Esc, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0, Backspace, A, B, C, D, E,
        F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z, Tab, Sym, Num, Shift, Ctrl, Alt, AltRight,
        Cmd, Space, Enter, Left, Right, Up, Down, Grave, Minus, Equal, BracketLeft, BracketRight, Backslash,
        Semicolon, Quote, Comma, Period, Slash, F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12,
    ]
};

impl KeyId {
    /// The table. A `match` with no `_` arm, so the compiler refuses to build if a key is
    /// added to the enum without a row here.
    pub const fn facts(self) -> KeyFacts {
        use KeyId::*;
        match self {
            Esc => control("esc", 0x29),
            Digit1 => typing("1", 0x1E, '1', '!'),
            Digit2 => typing("2", 0x1F, '2', '@'),
            Digit3 => typing("3", 0x20, '3', '#'),
            Digit4 => typing("4", 0x21, '4', '$'),
            Digit5 => typing("5", 0x22, '5', '%'),
            Digit6 => typing("6", 0x23, '6', '^'),
            Digit7 => typing("7", 0x24, '7', '&'),
            Digit8 => typing("8", 0x25, '8', '*'),
            Digit9 => typing("9", 0x26, '9', '('),
            Digit0 => typing("0", 0x27, '0', ')'),
            Backspace => control("backspace", 0x2A),
            A => typing("a", 0x04, 'a', 'A'),
            B => typing("b", 0x05, 'b', 'B'),
            C => typing("c", 0x06, 'c', 'C'),
            D => typing("d", 0x07, 'd', 'D'),
            E => typing("e", 0x08, 'e', 'E'),
            F => typing("f", 0x09, 'f', 'F'),
            G => typing("g", 0x0A, 'g', 'G'),
            H => typing("h", 0x0B, 'h', 'H'),
            I => typing("i", 0x0C, 'i', 'I'),
            J => typing("j", 0x0D, 'j', 'J'),
            K => typing("k", 0x0E, 'k', 'K'),
            L => typing("l", 0x0F, 'l', 'L'),
            M => typing("m", 0x10, 'm', 'M'),
            N => typing("n", 0x11, 'n', 'N'),
            O => typing("o", 0x12, 'o', 'O'),
            P => typing("p", 0x13, 'p', 'P'),
            Q => typing("q", 0x14, 'q', 'Q'),
            R => typing("r", 0x15, 'r', 'R'),
            S => typing("s", 0x16, 's', 'S'),
            T => typing("t", 0x17, 't', 'T'),
            U => typing("u", 0x18, 'u', 'U'),
            V => typing("v", 0x19, 'v', 'V'),
            W => typing("w", 0x1A, 'w', 'W'),
            X => typing("x", 0x1B, 'x', 'X'),
            Y => typing("y", 0x1C, 'y', 'Y'),
            Z => typing("z", 0x1D, 'z', 'Z'),
            Tab => control("tab", 0x2B),
            Sym => layer("sym"),
            Num => layer("num"),
            Shift => control("shift", 0xE1),
            Ctrl => control("ctrl", 0xE0),
            Alt => control("alt", 0xE2),
            AltRight => control("alt_right", 0xE6),
            Cmd => control("cmd", 0xE3),
            Space => typing("space", 0x2C, ' ', ' '),
            Enter => control("enter", 0x28),
            Left => control("left", 0x50),
            Right => control("right", 0x4F),
            Up => control("up", 0x52),
            Down => control("down", 0x51),
            Grave => typing("grave", 0x35, '`', '~'),
            Minus => typing("minus", 0x2D, '-', '_'),
            Equal => typing("equal", 0x2E, '=', '+'),
            BracketLeft => typing("bracket_left", 0x2F, '[', '{'),
            BracketRight => typing("bracket_right", 0x30, ']', '}'),
            Backslash => typing("backslash", 0x31, '\\', '|'),
            Semicolon => typing("semicolon", 0x33, ';', ':'),
            Quote => typing("quote", 0x34, '\'', '"'),
            Comma => typing("comma", 0x36, ',', '<'),
            Period => typing("period", 0x37, '.', '>'),
            Slash => typing("slash", 0x38, '/', '?'),
            F1 => control("f1", 0x3A),
            F2 => control("f2", 0x3B),
            F3 => control("f3", 0x3C),
            F4 => control("f4", 0x3D),
            F5 => control("f5", 0x3E),
            F6 => control("f6", 0x3F),
            F7 => control("f7", 0x40),
            F8 => control("f8", 0x41),
            F9 => control("f9", 0x42),
            F10 => control("f10", 0x43),
            F11 => control("f11", 0x44),
            F12 => control("f12", 0x45),
        }
    }

    /// Its name in board files.
    pub const fn name(self) -> &'static str {
        self.facts().name
    }

    /// Its HID usage code, if it sends one.
    pub const fn usage(self) -> Option<u16> {
        self.facts().usage
    }

    /// The key named `name` in a board file. `return` is accepted for `enter`.
    pub fn from_name(name: &str) -> Option<KeyId> {
        let name = if name == "return" { "enter" } else { name };
        ALL.iter().copied().find(|k| k.name() == name)
    }

    /// The key that sends HID usage `u` (the host's reverse lookup).
    pub fn from_usage(u: u16) -> Option<KeyId> {
        ALL.iter().copied().find(|k| k.usage() == Some(u))
    }

    /// The key and whether it needs Shift to type `c` on a US layout (`'?'` is Shift + `/`).
    pub fn for_char(c: char) -> Option<(KeyId, bool)> {
        let plain = ALL.iter().copied().find(|k| k.facts().plain == Some(c)).map(|k| (k, false));
        plain.or_else(|| ALL.iter().copied().find(|k| k.facts().shifted == Some(c)).map(|k| (k, true)))
    }

    /// Modifier keys are held, not typed: they never auto-repeat.
    pub fn is_modifier(self) -> bool {
        self.modifier().is_some()
    }

    /// Sym and Num switch layers and send nothing themselves.
    /// The letter, on the a to z keys: what swipe typing (`crate::glide`) slides across.
    pub fn letter(self) -> Option<char> {
        let mut chars = self.name().chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c.is_ascii_lowercase() => Some(c),
            _ => None,
        }
    }

    pub fn is_layer_toggle(self) -> bool {
        matches!(self, KeyId::Sym | KeyId::Num)
    }

    /// The modifier this key holds down, if it is one.
    pub fn modifier(self) -> Option<Modifiers> {
        match self {
            KeyId::Shift => Some(Modifiers::SHIFT),
            KeyId::Ctrl => Some(Modifiers::CONTROL),
            KeyId::Cmd => Some(Modifiers::COMMAND),
            KeyId::Alt | KeyId::AltRight => Some(Modifiers::OPTION),
            _ => None,
        }
    }

    /// The text printed on the key cap.
    pub fn legend(self) -> String {
        use KeyId::*;
        let special = match self {
            Backspace => Some("⌫"),
            Sym => Some("sym"),
            Num => Some("123"),
            Shift => Some("⇧"),
            Enter => Some("return"),
            Ctrl => Some("control"),
            Cmd => Some("⌘"),
            Alt | AltRight => Some("⌥"),
            Space => Some(""),
            Left => Some("◀"),
            Right => Some("▶"),
            Up => Some("▲"),
            Down => Some("▼"),
            _ => None,
        };
        match (special, self.facts().plain) {
            (Some(s), _) => s.to_string(),
            (None, Some(c)) => c.to_uppercase().to_string(),
            (None, None) => self.name().to_string(),
        }
    }
}

/// Held modifiers, as the one byte they take on the wire. A tiny bit set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Modifiers = Modifiers(0);
    pub const CONTROL: Modifiers = Modifiers(1);
    pub const SHIFT: Modifiers = Modifiers(2);
    pub const OPTION: Modifiers = Modifiers(4);
    pub const COMMAND: Modifiers = Modifiers(8);
    /// Every bit that means something; anything else on the wire is rejected.
    pub const ALL_BITS: u8 = 0x0F;

    /// From a wire byte; `None` if it has bits we don't know.
    pub const fn from_bits(b: u8) -> Option<Modifiers> {
        if b & !Self::ALL_BITS == 0 { Some(Modifiers(b)) } else { None }
    }
    pub const fn bits(self) -> u8 {
        self.0
    }
    pub const fn contains(self, other: Modifiers) -> bool {
        self.0 & other.0 == other.0
    }
    pub const fn union(self, other: Modifiers) -> Modifiers {
        Modifiers(self.0 | other.0)
    }
    /// These modifiers with `other` taken away.
    pub const fn without(self, other: Modifiers) -> Modifiers {
        Modifiers(self.0 & !other.0)
    }
}

/// `a | b` is `a.union(b)`.
impl BitOr for Modifiers {
    type Output = Modifiers;
    fn bitor(self, rhs: Modifiers) -> Modifiers {
        self.union(rhs)
    }
}

/// The Mac's virtual key code (Carbon `kVK_…`) for a HID usage: what the macOS host posts.
#[rustfmt::skip]
pub fn mac_virtual_key(usage: u16) -> Option<u16> {
    Some(match usage {
        0x04 => 0, 0x16 => 1, 0x07 => 2, 0x09 => 3, 0x0B => 4, 0x0A => 5, 0x1D => 6, 0x1B => 7, 0x06 => 8,
        0x19 => 9, 0x05 => 11, 0x14 => 12, 0x1A => 13, 0x08 => 14, 0x15 => 15, 0x1C => 16, 0x17 => 17,
        0x1E => 18, 0x1F => 19, 0x20 => 20, 0x21 => 21, 0x23 => 22, 0x22 => 23, 0x2E => 24, 0x26 => 25,
        0x24 => 26, 0x2D => 27, 0x25 => 28, 0x27 => 29, 0x30 => 30, 0x12 => 31, 0x18 => 32, 0x2F => 33,
        0x0C => 34, 0x13 => 35, 0x28 => 36, 0x0F => 37, 0x0D => 38, 0x34 => 39, 0x0E => 40, 0x33 => 41,
        0x31 => 42, 0x36 => 43, 0x38 => 44, 0x11 => 45, 0x10 => 46, 0x37 => 47, 0x2B => 48, 0x2C => 49,
        0x35 => 50, 0x2A => 51, 0x29 => 53, 0xE3 => 55, 0xE1 => 56, 0xE2 => 58, 0xE0 => 59, 0xE6 => 61,
        0x50 => 123, 0x4F => 124, 0x51 => 125, 0x52 => 126,
        // F1 to F12.
        0x3A => 122, 0x3B => 120, 0x3C => 99, 0x3D => 118, 0x3E => 96, 0x3F => 97, 0x40 => 98, 0x41 => 100, 0x42 => 101, 0x43 => 109, 0x44 => 103, 0x45 => 111,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn names_and_usages_are_unique_and_round_trip() {
        let names: BTreeSet<_> = ALL.iter().map(|k| k.name()).collect();
        assert_eq!(names.len(), ALL.len());
        for &k in ALL {
            assert_eq!(KeyId::from_name(k.name()), Some(k));
            if let Some(u) = k.usage() {
                assert_eq!(KeyId::from_usage(u), Some(k), "{k:?}");
                // Every key that sends something has a Mac key code (ported test).
                assert!(mac_virtual_key(u).is_some(), "{k:?} has no Mac key code");
            } else {
                assert!(k.is_layer_toggle());
            }
        }
    }

    #[test]
    fn every_printable_ascii_char_has_a_key() {
        for c in (0x20u8..=0x7E).map(char::from) {
            assert!(KeyId::for_char(c).is_some(), "no key types {c:?}");
        }
        assert_eq!(KeyId::for_char('?'), Some((KeyId::Slash, true)));
        assert_eq!(KeyId::for_char('a'), Some((KeyId::A, false)));
        assert_eq!(KeyId::for_char('A'), Some((KeyId::A, true)));
        assert_eq!(KeyId::for_char(' '), Some((KeyId::Space, false)));
    }

    #[test]
    fn modifiers_are_a_bit_set() {
        let m = Modifiers::SHIFT | Modifiers::COMMAND;
        assert_eq!(m.bits(), 0x0A);
        assert!(m.contains(Modifiers::SHIFT) && !m.contains(Modifiers::CONTROL));
        assert_eq!(Modifiers::from_bits(0x10), None);
        assert_eq!(KeyId::AltRight.modifier(), Some(Modifiers::OPTION));
    }
}
