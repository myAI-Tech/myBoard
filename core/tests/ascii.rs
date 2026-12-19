//! Every printable ASCII character (space to `~`) can be typed on every built-in board, and
//! actually comes out right: for each character we find the taps that type it on that board,
//! run them through the real input reducer, and check the key message it sends is the key (and
//! Shift) a US keyboard uses for that character.

use myboard_core::dsl::{Board, LayerName, Library};
use myboard_core::geometry::Point;
use myboard_core::input::{self, Event, InputState, Output, Phase};
use myboard_core::keys::{KeyId, Modifiers};
use myboard_core::layout::Zone;
use myboard_core::protocol::Message;
use myboard_core::reach;

/// The keys to hold, in order, to type `c` on `board` (the last is the one that types).
fn recipe(board: &Board, c: char) -> Option<Vec<KeyId>> {
    let on = |k: &KeyId| board.keys().any(|b| b == *k);
    // (Not with Shift on a key the board's shift layer types differently: period as `?`.)
    let reshifted = |k: &KeyId| board.layers.get(&LayerName::Shift).is_some_and(|m| m.contains_key(k));
    let direct = KeyId::for_char(c)
        .filter(|(k, shift)| on(k) && !(*shift && reshifted(k)))
        .map(|(k, shift)| if shift { vec![KeyId::Shift, k] } else { vec![k] });
    // Through a layer: [switch, (Shift,) key].
    let layered = || {
        board.layers.iter().filter(|(l, _)| on(&l.toggle_key())).find_map(|(layer, entries)| {
            entries.iter().filter(|(k, _)| on(k)).find_map(|(k, target)| {
                let plain = target.char_typed() == Some(c);
                let shifted = target.key_and_shift().is_some_and(|(tk, s)| !s && tk.facts().shifted == Some(c));
                match (plain, shifted) {
                    (true, _) => Some(vec![layer.toggle_key(), *k]),
                    (false, true) if *layer != LayerName::Shift => Some(vec![layer.toggle_key(), KeyId::Shift, *k]),
                    _ => None,
                }
            })
        })
    };
    direct.or_else(layered)
}

/// Presses each key of the recipe (holding them all), then lifts the last one, returning the
/// key-down it sent (the space bar types when it lifts, every other key when it goes down).
fn type_it(board: &Board, keys: &[KeyId]) -> Option<Message> {
    let touch = |s: &InputState, i: usize, k: KeyId, phase: Phase| {
        let e = Event::Touch { id: i as u32, phase, at: Point::default(), time: i as f64 * 0.01, zone: Zone::Key(k) };
        input::reduce(s, &e, &board.layers)
    };
    let held = keys[..keys.len() - 1]
        .iter()
        .enumerate()
        .fold(InputState::default(), |s, (i, k)| touch(&s, i, *k, Phase::Began).0);
    let (i, last) = (keys.len() - 1, keys[keys.len() - 1]);
    let (pressed, down) = touch(&held, i, last, Phase::Began);
    let (_, up) = touch(&pressed, i, last, Phase::Ended);
    down.into_iter().chain(up).find_map(|o| match o {
        Output::Send(m @ Message::Key { down: true, .. }) => Some(m),
        _ => None,
    })
}

#[test]
fn every_printable_ascii_character_is_reachable_on_every_board() {
    let lib = Library::builtin();
    for board in lib.boards() {
        assert_eq!(reach::missing_printable(board), Vec::<char>::new(), "board {}", board.name);
        for c in (0x20u8..=0x7E).map(char::from) {
            let keys = recipe(board, c).unwrap_or_else(|| panic!("{}: no way to type {c:?}", board.name));
            let (want_key, want_shift) = KeyId::for_char(c).unwrap();
            let want = Message::Key {
                usage: want_key.usage().unwrap(),
                mods: if want_shift { Modifiers::SHIFT } else { Modifiers::NONE },
                down: true,
            };
            assert_eq!(type_it(board, &keys), Some(want), "{}: typing {c:?} with {keys:?}", board.name);
        }
    }
}
