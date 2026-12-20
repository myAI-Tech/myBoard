//! Layout snapshots: each built-in board laid out at real device sizes, written as text and
//! compared with `tests/snapshots/*.snap`. A change to the engine or a board file that moves a
//! key shows up as a readable diff.
//!
//! To accept new layouts on purpose: `UPDATE_SNAPSHOTS=1 cargo test`, then review the diff.
//!
//! Every snapshot is also checked for the rules that must always hold: keys on screen and
//! below the top bar, no two keys overlapping, nothing on a reserved area, every key placed.

use myboard_core::dsl::{Board, Library, Side};
use myboard_core::geometry::{Rect, Size};
use myboard_core::keys::KeyId;
use myboard_core::layout::{self, Layout, Screen};
use std::path::PathBuf;

/// A device screen, landscape, in points.
struct Device {
    name: &'static str,
    size: Size,
    points_per_mm: f64,
    hinge: Option<Rect>,
}

/// The closed Duo's outer screen (a guess until measured, as in the prototype).
const DUO_CLOSED: Device =
    Device { name: "duo-closed", size: Size::new(780.0, 360.0), points_per_mm: 6.0, hinge: None };
/// The Duo opened flat, the hinge running top to bottom.
const DUO_OPEN: Device = Device {
    name: "duo-open",
    size: Size::new(860.0, 420.0),
    points_per_mm: 6.0,
    hinge: Some(Rect::new(418.0, 0.0, 24.0, 420.0)),
};
/// iPhone Air sideways: 912 x 420 pt, 460 ppi at 3x = 6.04 pt/mm.
const IPHONE_AIR: Device =
    Device { name: "iphone-air", size: Size::new(912.0, 420.0), points_per_mm: 6.04, hinge: None };
/// iPad (A16) sideways: 1180 x 820 pt, 264 ppi at 2x = 5.2 pt/mm.
const IPAD: Device = Device { name: "ipad", size: Size::new(1180.0, 820.0), points_per_mm: 5.2, hinge: None };

fn r(x: &Rect) -> String {
    format!("{:7.1} {:7.1} {:7.1} {:7.1}", x.x, x.y, x.width, x.height)
}

/// The layout as text: a header, the trackpad areas, then one line per key.
fn render(board: &Board, d: &Device, l: &Layout) -> String {
    let header = [
        format!(
            "board {} on {} ({} x {} pt, {} pt/mm)",
            board.name, d.name, d.size.width, d.size.height, d.points_per_mm
        ),
        format!(
            "pitch {:.1} pt ({:.1} mm), row {:.1} pt, clear {}, cramped {}",
            l.pitch,
            l.pitch / d.points_per_mm,
            l.row_height,
            l.clear,
            l.cramped
        ),
        format!("board    {}", r(&l.board)),
    ];
    let pads = l.trackpad.iter().map(|t| format!("trackpad {}", r(t)));
    let keys = l.keys.iter().map(|k| {
        let side = match k.side {
            Side::Left => "L",
            Side::Right => "R",
        };
        format!("{side} {:<13} {}", k.key.name(), r(&k.rect))
    });
    header.into_iter().chain(pads).chain(keys).collect::<Vec<_>>().join("\n") + "\n"
}

/// The rules every layout must keep.
fn check_rules(board: &Board, d: &Device, l: &Layout) {
    let screen = Rect::from_size(d.size);
    // The top bar, on boards that have one (the closed Duo's controls are in its island).
    let bar = if board.camera_button { 0.0 } else { 54.0 };
    for (i, a) in l.keys.iter().enumerate() {
        assert!(screen.contains_rect(&a.rect), "{:?} off screen", a.key);
        assert!(a.rect.y >= bar - 1e-9, "{:?} under the top bar", a.key);
        let home = screen.max_y() - myboard_core::layout::HOME_EDGE;
        assert!(a.rect.max_y() <= home + 1e-9, "{:?} on the home edge, where iOS takes the swipe", a.key);
        for b in &l.keys[i + 1..] {
            assert!(!a.rect.intersects(&b.rect), "{:?} overlaps {:?}", a.key, b.key);
        }
        for t in &l.trackpad {
            assert!(!a.rect.intersects(t), "{:?} is on the trackpad", a.key);
        }
    }
    assert!(l.clear, "a key is on a reserved area");
    assert_eq!(l.keys.len(), board.keys().count(), "every key is placed");
    assert!(l.pitch / d.points_per_mm <= board.unit.max_mm + 1e-9);
}

/// Compares with the stored snapshot (or writes it, with UPDATE_SNAPSHOTS=1).
fn snapshot(name: &str, text: &str) {
    let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "snapshots", &format!("{name}.snap")].iter().collect();
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&path, text).unwrap();
        return;
    }
    let stored = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("no snapshot at {}; run UPDATE_SNAPSHOTS=1 cargo test", path.display()));
    assert!(
        stored == text,
        "layout {name} changed. Expected:\n{stored}\nGot:\n{text}\n(UPDATE_SNAPSHOTS=1 cargo test accepts it)"
    );
}

fn run(board_name: &str, d: &Device) -> Layout {
    let lib = Library::builtin();
    let board = lib.board(board_name).unwrap();
    let l = layout::layout(board, &Screen { size: d.size, points_per_mm: d.points_per_mm, hinge: d.hinge }, &[]);
    check_rules(board, d, &l);
    snapshot(&format!("{board_name}@{}", d.name), &render(board, d, &l));
    l
}

#[test]
fn duo_closed() {
    let l = run("duo-closed", &DUO_CLOSED);
    // One block: the halves touch; keys at least 9 mm.
    assert!(l.trackpad.len() == 1 && !l.cramped);
}

#[test]
fn duo_open() {
    let l = run("split", &DUO_OPEN);
    let hinge = DUO_OPEN.hinge.unwrap();
    assert!(l.keys.iter().filter(|k| k.side == Side::Left).all(|k| k.rect.max_x() <= hinge.x));
    assert!(l.keys.iter().filter(|k| k.side == Side::Right).all(|k| k.rect.x >= hinge.max_x()));
}

#[test]
fn duo_thumbs() {
    // The Duo open with the back screen as trackpad: no trackpad on the front, so the keys
    // are bigger than `split` gets on the same screen, and each half stays on its own panel.
    let thumbs = run("duo-thumbs", &DUO_OPEN);
    let lib = Library::builtin();
    let split = layout::layout(
        lib.board("split").unwrap(),
        &Screen { size: DUO_OPEN.size, points_per_mm: DUO_OPEN.points_per_mm, hinge: DUO_OPEN.hinge },
        &[],
    );
    assert!(thumbs.trackpad.is_empty());
    assert!(thumbs.pitch > split.pitch, "{} vs {}", thumbs.pitch, split.pitch);
    let hinge = DUO_OPEN.hinge.unwrap();
    assert!(thumbs.keys.iter().filter(|k| k.side == Side::Left).all(|k| k.rect.max_x() <= hinge.x));
    assert!(thumbs.keys.iter().filter(|k| k.side == Side::Right).all(|k| k.rect.x >= hinge.max_x()));
}

#[test]
fn iphone_air() {
    let l = run("iphone-landscape", &IPHONE_AIR);
    // Return is 2u by 2u.
    let enter = l.keys.iter().find(|k| k.key == KeyId::Enter).unwrap();
    assert!((enter.rect.width - 2.0 * l.pitch).abs() < 1e-9 && (enter.rect.height - 2.0 * l.row_height).abs() < 1e-9);
    // One seamless board: the halves meet, centred on the screen.
    let side = |s| l.keys.iter().filter(|k| k.side == s).map(|k| k.rect).reduce(|a, b| a.union(&b)).unwrap();
    assert!((side(Side::Right).x - side(Side::Left).max_x()).abs() < 1e-9, "no gap between the halves");
    assert!((l.board.mid_x() - IPHONE_AIR.size.width / 2.0).abs() < 1e-9, "centred");
}

#[test]
fn ipad() {
    run("split", &IPAD);
    run("iphone-landscape", &IPAD);
}

#[test]
fn the_duo_camera_is_avoided_on_a_wider_board() {
    // A screen where the space bar would reach the bottom-right camera: the board must move.
    let lib = Library::builtin();
    let board = lib.board("duo-closed").unwrap();
    let wide = Screen { size: Size::new(900.0, 330.0), points_per_mm: 6.0, hinge: None };
    let l = layout::layout(board, &wide, &[]);
    assert!(l.clear);
    let camera = Rect::new(900.0 - 36.0, 330.0 - 36.0, 36.0, 36.0);
    assert!(l.keys.iter().all(|k| !k.rect.intersects(&camera)));
}

#[test]
fn keys_fill_the_width_and_centre_vertically() {
    let lib = Library::builtin();
    let board = lib.board("split").unwrap();
    // A tall screen: height to spare, so the width sets the pitch and the board is centred in
    // the space below the trackpad share.
    let s = Screen { size: Size::new(600.0, 900.0), points_per_mm: 20.0, hinge: None };
    let l = layout::layout(board, &s, &[]);
    assert!((l.board.width - (600.0 - 16.0)).abs() < 1e-6, "fills the width: {}", l.board.width);
    // (The usable area stops short of the home edge along the bottom.)
    let bottom = 900.0 - myboard_core::layout::HOME_EDGE;
    let area_top = 54.0 + (bottom - 54.0) * board.trackpad.share;
    let room = bottom - area_top;
    assert!(((l.board.y - area_top) - (bottom - l.board.max_y())).abs() < 1e-6 && l.board.height < room);
}

#[test]
fn the_closed_duo_puts_its_menu_button_round_the_camera_with_glass_kept_clear() {
    // The button sits on the camera the screen reports (here a 40 pt hole bottom right), and
    // the keys keep a margin of glass round it.
    let lib = Library::builtin();
    let board = lib.board("duo-closed").unwrap();
    let screen = Screen { size: DUO_CLOSED.size, points_per_mm: 6.0, hinge: None };
    let camera = Rect::new(780.0 - 50.0, 360.0 - 50.0, 40.0, 40.0);
    let l = layout::layout(board, &screen, &[camera]);
    let menu = l.menu.expect("the closed Duo has its menu round the camera");
    assert!((menu.mid_x() - camera.mid_x()).abs() < 1e-9 && (menu.mid_y() - camera.mid_y()).abs() < 1e-9);
    assert!(menu.width > camera.width);
    let clear = menu.inset(-6.0, -6.0); // at least 1 mm of glass round it
    assert!(l.clear && l.keys.iter().all(|k| !k.rect.intersects(&clear)));
    assert!(!l.cramped, "keys still at least 9 mm");
    assert!(l.stick.is_none(), "the stick is off until turned on in Arrange");
    // Boards without one have none.
    assert!(layout::layout(lib.board("split").unwrap(), &screen, &[camera]).menu.is_none());
}
