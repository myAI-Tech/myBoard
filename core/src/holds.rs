//! Hold keys: keys that do something else when held a moment alone.
//!
//! A tap types the key as always; held still for [`HOLD_ACTION`] seconds, with no other key
//! going down meanwhile, the key does its hold action instead and types nothing. Sym held
//! opens the emoji picker; W and O are yours to set (search and a screenshot to start with),
//! and Q switches to your next keyboard style (the sweep, Hex, ...).
//! G+H and 1+0 are listed too: held together they're the handles that move and size the board
//! (`crate::handles`).
//!
//! Each hold key's cap shows a small coloured corner, so it's easy to remember which keys do
//! something held, and the legend ([`Holds::legend`]) lists them all, like a glossary.
//!
//! | colour  | meaning                                   |
//! |---------|-------------------------------------------|
//! | Handle  | grey: G+H and 1+0, the resize handles      |
//! | System  | yellow: the computer's own (Sym: emoji)    |
//! | Yours   | blue: set by you (Q, W, O)                 |
//!
//! Pure data and lookups; the reducer (`crate::input`) does the timing.

use crate::keys::{KeyId, Modifiers};
use crate::tiles::Action;

/// Seconds a hold key must be held alone before its hold action happens. A little longer
/// than a slow tap, so typing never sets one off.
pub const HOLD_ACTION: f64 = 0.45;

/// A hold key's corner colour: what kind of thing it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HoldColour {
    /// The resize handles (G+H, 1+0).
    Handle,
    /// The computer's own feature (the emoji picker).
    System,
    /// One you set.
    Yours,
}

/// One hold key: the key, what holding it does (`None` for the handles, which pair up instead
/// of acting alone), a word for the legend, and its colour.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hold {
    pub key: KeyId,
    pub action: Option<Action>,
    pub label: &'static str,
    pub colour: HoldColour,
}

/// The hold keys in use.
#[derive(Debug, Clone, PartialEq)]
pub struct Holds(Vec<Hold>);

impl Holds {
    /// The ones built in: the handles, emoji on Sym, and two of yours to start with.
    pub fn builtin() -> Holds {
        let handle = |key| Hold { key, action: None, label: "Resize (held in a pair)", colour: HoldColour::Handle };
        let ctrl_cmd = Modifiers::CONTROL | Modifiers::COMMAND;
        Holds(vec![
            handle(KeyId::G),
            handle(KeyId::H),
            handle(KeyId::Digit1),
            handle(KeyId::Digit0),
            Hold {
                key: KeyId::Sym,
                action: Some(Action::Chord(KeyId::Space, ctrl_cmd)),
                label: "Emoji",
                colour: HoldColour::System,
            },
            Hold { key: KeyId::Q, action: Some(Action::NextStyle), label: "Next style", colour: HoldColour::Yours },
            Hold {
                key: KeyId::W,
                action: Some(Action::Chord(KeyId::Space, Modifiers::COMMAND)),
                label: "Search",
                colour: HoldColour::Yours,
            },
            Hold {
                key: KeyId::O,
                action: Some(Action::Chord(KeyId::Digit4, Modifiers::COMMAND | Modifiers::SHIFT)),
                label: "Screenshot",
                colour: HoldColour::Yours,
            },
        ])
    }

    /// No hold keys at all.
    pub fn none() -> Holds {
        Holds(Vec::new())
    }

    /// The hold key for `key`, if it is one.
    pub fn get(&self, key: KeyId) -> Option<&Hold> {
        self.0.iter().find(|h| h.key == key)
    }

    /// What holding `key` alone does, if anything.
    pub fn action(&self, key: KeyId) -> Option<Action> {
        self.get(key).and_then(|h| h.action)
    }

    /// Every hold key, for the legend: the handles first, then the rest as listed.
    pub fn legend(&self) -> &[Hold] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sym_holds_for_emoji_and_the_handles_have_no_action_of_their_own() {
        let h = Holds::builtin();
        assert_eq!(h.action(KeyId::Sym), Some(Action::Chord(KeyId::Space, Modifiers::CONTROL | Modifiers::COMMAND)));
        assert_eq!(h.get(KeyId::G).map(|g| g.colour), Some(HoldColour::Handle));
        assert_eq!(h.action(KeyId::G), None, "G pairs with H; alone it just types");
        assert_eq!(h.action(KeyId::A), None);
        assert_eq!(h.action(KeyId::Q), Some(Action::NextStyle), "Q swaps keyboard styles");
        assert_eq!(h.legend().len(), 8);
    }
}
