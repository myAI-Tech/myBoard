//! Theme files: the shared look (`style/themes/*.toml`). Colours are named tokens
//! (`cap`, `legend`, `accent`, ...) so every app draws from the same palette.

use crate::dsl::DslError;
use serde::Deserialize;
use std::collections::BTreeMap;

/// A colour, from `#rrggbb` or `#rrggbbaa`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    /// Reads `#rrggbb` (opaque) or `#rrggbbaa`.
    pub fn parse(s: &str) -> Option<Color> {
        let hex = s.strip_prefix('#')?;
        if !(hex.len() == 6 || hex.len() == 8) || !hex.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        let a = if hex.len() == 8 { byte(6)? } else { 255 };
        Some(Color { r: byte(0)?, g: byte(2)?, b: byte(4)?, a })
    }
}

/// How keys are drawn. Sizes are fractions of the key pitch.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyStyle {
    /// Space between caps.
    pub gap: f64,
    /// Corner radius.
    pub corner: f64,
    /// Single characters.
    pub legend_size: f64,
    /// Words like "return".
    pub label_size: f64,
    /// The pop-up above a pressed key.
    pub preview_size: f64,
    /// Opacity of whichever layer (keys or trackpad) isn't in use.
    pub dimmed_layer: f64,
}

/// The top bar, in points.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarStyle {
    pub height_pt: f64,
    pub button_pt: f64,
    pub padding_pt: f64,
    pub spacing_pt: f64,
}

/// How touch feels; feeds [`crate::input::Tuning::from_feel`].
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Feel {
    /// Travel that turns a touch off the keys into the trackpad.
    pub drag_threshold_pt: f64,
    /// Auto-trackpad goes back to keys after this many seconds idle.
    pub idle_revert_s: f64,
    /// Pointer speed at slow finger speeds.
    pub pointer_speed: f64,
    /// How much faster quick flicks go (0 none, 1 normal, 2 a lot).
    pub acceleration: f64,
}

/// A whole theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub name: String,
    /// Token -> colour.
    pub colors: BTreeMap<String, Color>,
    pub keys: KeyStyle,
    pub bar: BarStyle,
    pub feel: Feel,
}

/// Tokens every theme must define (apps rely on them).
pub const REQUIRED_COLORS: &[&str] =
    &["background", "base", "cap", "cap_pressed", "legend", "bar", "accent", "ok", "waiting", "paused"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTheme {
    name: String,
    colors: BTreeMap<String, String>,
    keys: KeyStyle,
    bar: BarStyle,
    feel: Feel,
}

impl Theme {
    /// Reads and checks a theme file.
    pub fn parse(src: &str) -> Result<Theme, DslError> {
        let raw: RawTheme = toml::from_str(src).map_err(|e| DslError::Toml(e.to_string()))?;
        let colors = raw
            .colors
            .iter()
            .map(|(token, hex)| {
                Color::parse(hex)
                    .map(|c| (token.clone(), c))
                    .ok_or_else(|| DslError::Theme(format!("colour `{token} = {hex:?}` isn't #rrggbb or #rrggbbaa")))
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;
        if let Some(missing) = REQUIRED_COLORS.iter().find(|t| !colors.contains_key(**t)) {
            return Err(DslError::Theme(format!("missing colour `{missing}`")));
        }
        Ok(Theme { name: raw.name, colors, keys: raw.keys, bar: raw.bar, feel: raw.feel })
    }

    /// The colour for a token.
    pub fn color(&self, token: &str) -> Option<Color> {
        self.colors.get(token).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse() {
        assert_eq!(Color::parse("#0a84ff"), Some(Color { r: 0x0a, g: 0x84, b: 0xff, a: 255 }));
        assert_eq!(Color::parse("#00000080").map(|c| c.a), Some(0x80));
        assert_eq!(Color::parse("0a84ff"), None);
        assert_eq!(Color::parse("#0a84f"), None);
        assert_eq!(Color::parse("#zz84ff"), None);
    }

    #[test]
    fn the_default_theme_loads() {
        let t = Theme::parse(crate::builtin::THEME).unwrap();
        assert_eq!(t.color("accent"), Color::parse("#0a84ff"));
        assert!(t.keys.gap > 0.0 && t.keys.gap < 0.5);
    }

    #[test]
    fn a_missing_token_is_refused() {
        let src = crate::builtin::THEME.replace("accent ", "accentx ");
        assert!(Theme::parse(&src).unwrap_err().to_string().contains("accent"));
    }
}
