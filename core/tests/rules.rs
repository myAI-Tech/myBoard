//! The layout rules (`myboard_core::rules`) hold everywhere: every built-in board, on each
//! screen it's used on, in every style, with no rows, every row, or rows to the side, left
//! where it lands or dragged as far as it goes in each direction.
//!
//! When this fails it names the rule, the case and what broke it. To see the case, draw it:
//! `cargo run -q -p myboard-core --example preview -- board=... w=... h=... mode=...`.

use myboard_core::arrange::{self, Arrangement, Mode};
use myboard_core::dsl::Library;
use myboard_core::geometry::{Rect, Size};
use myboard_core::layout::{self, Screen};
use myboard_core::rules;
use myboard_core::tiles::{Spot, Tile, Tiles};

/// A screen a board is used on: its size, the top bar, and the camera (as the app reports it).
struct Case {
    board: &'static str,
    size: (f64, f64),
    bar: f64,
    camera: Option<Rect>,
}

const CASES: &[Case] = &[
    // The closed Duo, upright with the camera at the top right, and sideways with it low on
    // the right (no top bar: the island has the controls).
    Case { board: "duo-closed", size: (461.0, 678.0), bar: 0.0, camera: Some(Rect::new(395.0, 30.0, 34.0, 34.0)) },
    Case { board: "duo-closed", size: (678.0, 461.0), bar: 0.0, camera: Some(Rect::new(614.0, 395.0, 34.0, 34.0)) },
    // A phone sideways, with the top bar.
    Case { board: "iphone-landscape", size: (912.0, 420.0), bar: 54.0, camera: None },
    // An iPad.
    Case { board: "split", size: (1180.0, 820.0), bar: 54.0, camera: None },
];

fn rows(list: &[(Spot, &[Tile])]) -> Tiles {
    list.iter().fold(Tiles::default(), |t, (spot, pieces)| {
        let mut stack = t.stack(*spot);
        for (slot, p) in stack.iter_mut().zip(pieces.iter()) {
            *slot = Some(*p);
        }
        t.with_stack(*spot, stack)
    })
}

#[test]
fn every_screen_style_row_and_drag_keeps_the_layout_rules() {
    let lib = Library::builtin();
    let modes = [None, Some(Mode::Bridge), Some(Mode::Split), Some(Mode::OneHand), Some(Mode::Full), Some(Mode::Hex)];
    let tile_sets = [
        Tiles::default(),
        rows(&[(Spot::Above, &[Tile::TouchBar, Tile::Media, Tile::System])]),
        rows(&[(Spot::Above, &[Tile::TouchBar]), (Spot::Left, &[Tile::Trackpad, Tile::TouchBar])]),
    ];
    let drags = [(0.0, 0.0), (-3000.0, -3000.0), (3000.0, 3000.0), (-3000.0, 3000.0), (3000.0, -3000.0)];
    let mut failures = Vec::new();
    for c in CASES {
        let (w, h) = c.size;
        let board = lib.board(c.board).unwrap();
        let screen = Screen { size: Size::new(w, h), points_per_mm: 6.0, hinge: None };
        let laid = layout::layout(board, &screen, &c.camera.into_iter().collect::<Vec<_>>());
        let area = Rect::new(0.0, c.bar, w, h - c.bar);
        for mode in modes {
            for fan in [None, Some(false)] {
                for (ti, tiles) in tile_sets.iter().enumerate() {
                    for (dx, dy) in drags {
                        let a = Arrangement { mode, fan, tiles: *tiles, dx, dy, ..Arrangement::default() };
                        let l = arrange::arrange(&laid, area, true, &a);
                        let mut broken = rules::check(&l, Rect::new(0.0, 0.0, w, h), area);
                        if (dx, dy) == (0.0, 0.0) && ti == 0 {
                            broken.extend(rules::keys_share(&l, area));
                        }
                        for b in broken {
                            failures.push(format!(
                                "{} {w}x{h} mode={mode:?} fan={fan:?} rows#{ti} drag=({dx},{dy}): {b}",
                                c.board
                            ));
                        }
                    }
                }
            }
        }
    }
    failures.sort();
    failures.dedup();
    assert!(
        failures.is_empty(),
        "{} broken:\n{}",
        failures.len(),
        failures.iter().take(60).cloned().collect::<Vec<_>>().join("\n")
    );
}
