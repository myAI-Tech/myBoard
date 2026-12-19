//! What each key shows right now: the legend on its cap for the layer on screen and Shift.
//!
//! The apps draw whatever [`legend`] returns, so every app labels keys the same way and the
//! rules live (and are tested) in one place.

use crate::dsl::{LayerName, Layers};
use crate::keys::KeyId;

/// The legend for `key`, with `layer` showing (`None` for plain letters) and Shift held or caps
/// lock on (`shifted`).
///
/// - On a layer, a key the layer changes shows what it types there (`q` shows `!` on Sym).
/// - The key that switched the layer on shows `abc`: tap it to go back to letters.
/// - Letters are lower case, upper case with Shift.
/// - With Shift, number and punctuation keys show their shifted character (`1` shows `!`).
/// - Everything else shows its usual legend (`⌫`, `return`, `⌘`, ...).
pub fn legend(key: KeyId, layer: Option<LayerName>, shifted: bool, layers: &Layers) -> String {
    if let Some(on) = layer {
        if key == on.toggle_key() {
            return "abc".to_string();
        }
        let target = layers.get(&on).and_then(|entries| entries.get(&key));
        if let Some(t) = target {
            return t
                .char_typed()
                .map(String::from)
                .unwrap_or_else(|| t.key_and_shift().map_or_else(String::new, |(k, _)| k.legend()));
        }
    }
    // Shifted, a key the board types differently (period as `?`) shows that.
    if shifted
        && layer.is_none()
        && let Some(c) = layers.get(&LayerName::Shift).and_then(|m| m.get(&key)).and_then(|t| t.char_typed())
    {
        return c.to_string();
    }
    let facts = key.facts();
    match (facts.plain, facts.shifted) {
        (Some(c), _) if c.is_ascii_alphabetic() => if shifted { c.to_ascii_uppercase() } else { c }.to_string(),
        (Some(c), Some(s)) if c != ' ' => if shifted { s } else { c }.to_string(),
        _ => key.legend(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsl::Library;

    fn layers() -> Layers {
        Library::builtin().board("split").expect("the split board ships").layers.clone()
    }

    #[test]
    fn letters_follow_shift() {
        let l = layers();
        assert_eq!(legend(KeyId::Q, None, false, &l), "q");
        assert_eq!(legend(KeyId::Q, None, true, &l), "Q");
    }

    #[test]
    fn numbers_and_punctuation_show_what_shift_types() {
        let l = layers();
        assert_eq!(legend(KeyId::Digit1, None, false, &l), "1");
        assert_eq!(legend(KeyId::Digit1, None, true, &l), "!");
        assert_eq!(legend(KeyId::Minus, None, true, &l), "_");
        // Slash's Shift is the board's own: backslash, so both slashes share one key.
        assert_eq!(legend(KeyId::Slash, None, true, &l), "\\");
    }

    #[test]
    fn a_layer_shows_its_own_characters_and_the_way_back() {
        let l = layers();
        let sym = Some(LayerName::Sym);
        let typed = l[&LayerName::Sym][&KeyId::Q].char_typed().expect("Sym puts a character on q");
        assert_eq!(legend(KeyId::Q, sym, false, &l), typed.to_string());
        assert_eq!(legend(KeyId::Sym, sym, false, &l), "abc");
        // Keys the layer leaves alone keep their legend.
        assert_eq!(legend(KeyId::Backspace, sym, false, &l), "⌫");
    }

    #[test]
    fn named_keys_keep_their_legend() {
        let l = layers();
        assert_eq!(legend(KeyId::Enter, None, true, &l), "return");
        assert_eq!(legend(KeyId::Space, None, false, &l), "");
        assert_eq!(legend(KeyId::Shift, None, false, &l), "⇧");
    }
}
