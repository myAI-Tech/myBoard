//! Which characters a board can type, and which printable ASCII it can't.
//!
//! A character is reachable when a key on the board types it on its own, or with Shift (if the
//! board has a Shift key), or through a layer whose switch key (Sym or Num) is on the board.

use crate::dsl::Board;
use crate::keys::KeyId;
use std::collections::BTreeSet;

/// Every character `board` can type.
pub fn reachable(board: &Board) -> BTreeSet<char> {
    let on_board: BTreeSet<KeyId> = board.keys().collect();
    let has_shift = on_board.contains(&KeyId::Shift);

    // Typed by a key directly, or with Shift.
    let direct = on_board.iter().flat_map(|k| {
        let f = k.facts();
        [f.plain, if has_shift { f.shifted } else { None }]
    });

    // Typed through a layer: its switch and the key must both be on the board. The layer adds
    // Shift by itself when the character needs it, so no Shift key is required. When it
    // doesn't, holding Shift as well types the shifted character (Sym + Shift + Tab is `~`).
    let layered = board
        .layers
        .iter()
        .filter(|(layer, _)| on_board.contains(&layer.toggle_key()))
        .flat_map(|(_, entries)| entries.iter())
        .filter(|(key, _)| on_board.contains(key))
        .flat_map(|(_, target)| {
            let with_shift = match target.key_and_shift() {
                Some((k, false)) if has_shift => k.facts().shifted,
                _ => None,
            };
            [target.char_typed(), with_shift]
        });

    direct.chain(layered).flatten().collect()
}

/// The printable ASCII characters (space to `~`) the board can't type, in order.
pub fn missing_printable(board: &Board) -> Vec<char> {
    let have = reachable(board);
    (0x20u8..=0x7E).map(char::from).filter(|c| !have.contains(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_needs_its_switch_on_the_board() {
        let src = |rows: &str| {
            format!("name = \"t\"\ncolumns = 2\n[[half]]\nside = \"left\"\nrows = [{rows}]\n[layer.sym]\na = \"!\"\n")
        };
        let with = crate::dsl::Board::parse(&src("\"sym a\"")).unwrap();
        let without = crate::dsl::Board::parse(&src("\"b a\"")).unwrap();
        assert!(reachable(&with).contains(&'!'));
        assert!(!reachable(&without).contains(&'!'));
        // No Shift key: no capitals.
        assert!(!reachable(&with).contains(&'A') && reachable(&with).contains(&'a'));
    }
}
