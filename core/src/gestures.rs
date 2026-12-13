//! What a two-handed spread (or pinch) on the back does: the person's own choice, from
//! `style/gestures.toml`.
//!
//! [`crate::rearpad`] only recognises the spread ("two fingers each hand, left thumb held").
//! This module reads the file that maps each of those *slots* to an [`Action`], and turns an
//! action into what the app does: an [`input::Event`] for the keyboard (switch layer) and/or
//! messages for the host (a hotkey). Like the board files, the file is checked strictly: an
//! unknown slot, action or key name is an error naming it.

use crate::dsl::LayerName;
use crate::input;
use crate::keys::{KeyId, Modifiers};
use crate::protocol::Message;
use crate::rearpad::{Spread, Thumbs, Way};
use serde::Deserialize;
use std::collections::BTreeMap;

/// What one slot does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Show one layer: plain letters (`None`), Sym or Num.
    Layer(Option<LayerName>),
    /// The next layer the board has.
    NextLayer,
    /// Press and release a hotkey.
    Keys { key: KeyId, mods: Modifiers },
}

/// The spread slots and what each does.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Gestures {
    spreads: BTreeMap<Spread, Action>,
}

/// A problem in a gestures file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GestureError {
    #[error("gestures file: {0}")]
    Toml(String),
    #[error("gestures file: unknown slot `{0}` (try \"out-2\", \"in-2\", \"out-3+both\", ...)")]
    Slot(String),
    #[error("gestures file: slot `{0}`: {1}")]
    Action(String, String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    spread: BTreeMap<String, String>,
}

impl Gestures {
    /// Reads a gestures file. Fails on the first problem.
    pub fn parse(src: &str) -> Result<Gestures, GestureError> {
        let raw: Raw = toml::from_str(src).map_err(|e| GestureError::Toml(e.message().to_string()))?;
        let spreads = raw
            .spread
            .iter()
            .map(|(slot, action)| {
                let spread = parse_slot(slot).ok_or_else(|| GestureError::Slot(slot.clone()))?;
                let action = parse_action(action).map_err(|why| GestureError::Action(slot.clone(), why))?;
                Ok((spread, action))
            })
            .collect::<Result<_, _>>()?;
        Ok(Gestures { spreads })
    }

    /// The gestures file that ships with myBoard (`style/gestures.toml`).
    pub fn builtin() -> Gestures {
        Gestures::parse(crate::builtin::GESTURES).expect("the built-in gestures file is valid")
    }

    /// What a spread does, if its slot is set.
    pub fn action(&self, spread: Spread) -> Option<Action> {
        self.spreads.get(&spread).copied()
    }
}

/// `"out-2"`, `"in-3+left"`, `"out-2+both"` ... -> the spread it names.
fn parse_slot(s: &str) -> Option<Spread> {
    let (way, rest) = match s.strip_prefix("out-") {
        Some(rest) => (Way::Out, rest),
        None => (Way::In, s.strip_prefix("in-")?),
    };
    let (count, thumbs) = rest.split_once('+').unwrap_or((rest, ""));
    let per_hand = match count {
        "2" => 2,
        "3" => 3,
        _ => return None,
    };
    let thumbs = match thumbs {
        "" => Thumbs { left: false, right: false },
        "left" => Thumbs { left: true, right: false },
        "right" => Thumbs { left: false, right: true },
        "both" => Thumbs { left: true, right: true },
        _ => return None,
    };
    Some(Spread { way, per_hand, thumbs })
}

/// `"next-layer"`, `"letters"`, `"sym"`, `"num"` or `"keys:ctrl+alt+t"` -> the action.
fn parse_action(s: &str) -> Result<Action, String> {
    match s {
        "next-layer" => return Ok(Action::NextLayer),
        "letters" => return Ok(Action::Layer(None)),
        _ => {}
    }
    if let Some(layer) = LayerName::from_name(s) {
        return Ok(Action::Layer(Some(layer)));
    }
    let chord = s.strip_prefix("keys:").ok_or_else(|| format!("unknown action `{s}`"))?;
    // Every part but the last is a modifier; the last is the key itself.
    let parts: Vec<&str> = chord.split('+').collect();
    let (last, mods) = parts.split_last().ok_or("empty hotkey")?;
    let key = |name: &str| KeyId::from_name(name).ok_or(format!("unknown key `{name}`"));
    let mods = mods.iter().try_fold(Modifiers::NONE, |held, name| {
        key(name)?.modifier().map(|m| held | m).ok_or(format!("`{name}` is not a modifier"))
    })?;
    let key = key(last)?;
    if key.usage().is_none() || key.is_modifier() {
        return Err(format!("`{last}` can't end a hotkey"));
    }
    Ok(Action::Keys { key, mods })
}

/// What the app does for an action: an event for the keyboard reducer, and messages for the
/// host (sealed, like every key).
pub fn perform(action: Action) -> (Option<input::Event>, Vec<Message>) {
    match action {
        Action::Layer(layer) => (Some(input::Event::ChooseLayer(layer)), Vec::new()),
        Action::NextLayer => (Some(input::Event::NextLayer), Vec::new()),
        Action::Keys { key, mods } => {
            let usage = key.usage().expect("checked when the file was read");
            (None, [true, false].map(|down| Message::Key { usage, mods, down }).to_vec())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(per_hand: u8, left: bool, right: bool) -> Spread {
        Spread { way: Way::Out, per_hand, thumbs: Thumbs { left, right } }
    }

    fn pinch(per_hand: u8, left: bool, right: bool) -> Spread {
        Spread { way: Way::In, ..out(per_hand, left, right) }
    }

    #[test]
    fn the_builtin_file_loads() {
        let g = Gestures::builtin();
        // Spreading out switches layers; pinching in with two fingers each comes back to the
        // letters from any layer.
        assert_eq!(g.action(out(2, false, false)), Some(Action::NextLayer));
        assert_eq!(g.action(out(2, true, false)), Some(Action::Layer(Some(LayerName::Sym))));
        assert_eq!(g.action(out(2, false, true)), Some(Action::Layer(Some(LayerName::Num))));
        assert_eq!(g.action(pinch(2, false, false)), Some(Action::Layer(None)));
        let spotlight = Action::Keys { key: KeyId::Space, mods: Modifiers::COMMAND };
        assert_eq!(g.action(pinch(3, false, false)), Some(spotlight));
        assert_eq!(g.action(out(3, true, true)), None);
    }

    #[test]
    fn no_thumbs_and_both_thumbs_are_slots_of_their_own() {
        let src = "[spread]\n\"out-2\" = \"sym\"\n\"out-2+both\" = \"num\"";
        let g = Gestures::parse(src).unwrap();
        assert_eq!(g.action(out(2, false, false)), Some(Action::Layer(Some(LayerName::Sym))));
        assert_eq!(g.action(out(2, true, true)), Some(Action::Layer(Some(LayerName::Num))));
        assert_eq!(g.action(out(2, true, false)), None);
    }

    #[test]
    fn hotkeys_press_and_release_with_their_modifiers() {
        let g = Gestures::parse("[spread]\n\"in-3+both\" = \"keys:ctrl+alt+t\"").unwrap();
        let (event, sent) = perform(g.action(pinch(3, true, true)).unwrap());
        let mods = Modifiers::CONTROL | Modifiers::OPTION;
        assert_eq!(event, None);
        assert_eq!(sent, [true, false].map(|down| Message::Key { usage: 0x17, mods, down }));
    }

    #[test]
    fn layer_actions_go_to_the_keyboard() {
        assert_eq!(perform(Action::NextLayer), (Some(input::Event::NextLayer), vec![]));
        let num = perform(Action::Layer(Some(LayerName::Num))).0;
        assert_eq!(num, Some(input::Event::ChooseLayer(Some(LayerName::Num))));
    }

    #[test]
    fn mistakes_are_errors_naming_the_slot() {
        let bad = |src: &str| Gestures::parse(&format!("[spread]\n{src}")).unwrap_err().to_string();
        assert!(bad("\"out-4\" = \"sym\"").contains("unknown slot `out-4`"));
        assert!(bad("\"2\" = \"sym\"").contains("unknown slot `2`"), "the way must be named");
        assert!(bad("\"in-2+nose\" = \"sym\"").contains("unknown slot"));
        assert!(bad("\"out-2\" = \"emoji\"").contains("unknown action `emoji`"));
        assert!(bad("\"out-2\" = \"keys:cmd+banana\"").contains("unknown key `banana`"));
        assert!(bad("\"out-2\" = \"keys:a+b\"").contains("`a` is not a modifier"));
        assert!(bad("\"out-2\" = \"keys:cmd+shift\"").contains("can't end a hotkey"));
        assert!(Gestures::parse("[swipe]\n").is_err(), "unknown tables are typos");
    }
}
