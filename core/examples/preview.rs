//! A picture of a layout, as SVG, to look at a board on a screen without a device.
//!
//! ```text
//! cargo run -q -p myboard-core --example preview -- board=duo-closed w=461 h=678 \
//!     camera=392,14,34,34 mode=onehand above=touchBar,media > board.svg
//! ```
//!
//! Every setting is `name=value`, all optional:
//!
//! | name        | what                                                              |
//! |-------------|-------------------------------------------------------------------|
//! | `board`     | a built-in board (`duo-closed`, `split`, `iphone-landscape`, ...) |
//! | `w`, `h`    | the screen, points                                                |
//! | `ppmm`      | points per millimetre (6)                                         |
//! | `camera`    | a camera cutout, `x,y,w,h`                                        |
//! | `bar`       | the top bar's height (0)                                          |
//! | `mode`      | `bridge`, `split`, `onehand`, `full`, `hex`                       |
//! | `fan`       | `true` or `false`                                                 |
//! | `dx`, `dy`  | moved this far                                                    |
//! | `scale`     | 0.5 to 1                                                          |
//! | `above`, `below`, `left`, `right`, `between` | pieces in that spot, nearest the keys first: `trackpad`, `touchBar`, `media`, `system`, `gestures`, `empty` |
//!
//! Drawn: the glass, keys (turned as laid out), rows of buttons, trackpads, the island and the
//! status iOS keeps by the camera (outlined red), and any rule the layout breaks
//! (`myboard_core::rules`), listed under the picture.

use myboard_core::arrange::{self, Arrangement, Mode};
use myboard_core::dsl::Library;
use myboard_core::geometry::{Rect, Size};
use myboard_core::layout::{self, Screen};
use myboard_core::rules;
use myboard_core::tiles::{Spot, Tile, Tiles};

fn main() {
    let args: Vec<(String, String)> = std::env::args()
        .skip(1)
        .filter_map(|a| a.split_once('=').map(|(k, v)| (k.to_string(), v.to_string())))
        .collect();
    let get = |k: &str| args.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let num = |k: &str, d: f64| get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let rect = |v: &str| {
        let n: Vec<f64> = v.split(',').filter_map(|p| p.parse().ok()).collect();
        (n.len() == 4).then(|| Rect::new(n[0], n[1], n[2], n[3]))
    };

    let lib = Library::builtin();
    let board = lib.board(get("board").unwrap_or("duo-closed")).expect("a built-in board");
    let (w, h) = (num("w", 461.0), num("h", 678.0));
    let screen = Screen { size: Size::new(w, h), points_per_mm: num("ppmm", 6.0), hinge: None };
    let cutouts: Vec<Rect> = get("camera").and_then(rect).into_iter().collect();
    let bar = num("bar", 0.0);
    let area = Rect::new(0.0, bar, w, h - bar);

    let piece = |name: &str| match name {
        "trackpad" => Some(Tile::Trackpad),
        "touchBar" => Some(Tile::TouchBar),
        "media" => Some(Tile::Media),
        "system" => Some(Tile::System),
        "gestures" => Some(Tile::Gestures),
        "empty" => Some(Tile::Empty),
        _ => None,
    };
    let mut tiles = Tiles::default();
    for (name, spot) in [
        ("above", Spot::Above),
        ("below", Spot::Below),
        ("left", Spot::Left),
        ("right", Spot::Right),
        ("between", Spot::Between),
    ] {
        let list: Vec<Tile> = get(name).map(|v| v.split(',').filter_map(piece).collect()).unwrap_or_default();
        let mut stack = tiles.stack(spot);
        for (slot, t) in stack.iter_mut().zip(list) {
            *slot = Some(t);
        }
        tiles = tiles.with_stack(spot, stack);
    }
    let a = Arrangement {
        mode: match get("mode") {
            Some("bridge") => Some(Mode::Bridge),
            Some("split") => Some(Mode::Split),
            Some("onehand") => Some(Mode::OneHand),
            Some("full") => Some(Mode::Full),
            Some("hex") => Some(Mode::Hex),
            _ => None,
        },
        fan: get("fan").map(|v| v == "true"),
        dx: num("dx", 0.0),
        dy: num("dy", 0.0),
        scale: num("scale", 1.0),
        tiles,
        ..Arrangement::default()
    };

    let laid = layout::layout(board, &screen, &cutouts);
    let l = arrange::arrange(&laid, area, !board.trackpad.place.is_empty(), &a);
    let broken = rules::check(&l, Rect::new(0.0, 0.0, w, h), area);

    let mut svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{}' viewBox='0 0 {w} {}' font-family='-apple-system,Helvetica' >\n",
        h + 18.0 * broken.len() as f64 + 10.0,
        h + 18.0 * broken.len() as f64 + 10.0
    );
    let rect_svg = |r: &Rect, extra: &str| {
        format!("<rect x='{:.1}' y='{:.1}' width='{:.1}' height='{:.1}' {extra}/>\n", r.x, r.y, r.width, r.height)
    };
    svg += &rect_svg(&Rect::new(0.0, 0.0, w, h), "rx='28' fill='#0b0c0e'");
    for t in &l.trackpad {
        svg += &rect_svg(&t.inset(4.0, 4.0), "rx='12' fill='#16181b' stroke='#2a2d31'");
    }
    for t in &l.tiles {
        for b in &t.buttons {
            svg += &rect_svg(&b.rect.inset(1.5, 1.5), "rx='6' fill='#1d2024' stroke='#30343a'");
            svg += &format!(
                "<text x='{:.1}' y='{:.1}' font-size='{:.1}' fill='#bbb' text-anchor='middle' dominant-baseline='middle'>{}</text>\n",
                b.rect.mid_x(),
                b.rect.mid_y(),
                (b.rect.height * 0.3).min(11.0),
                b.label
            );
        }
    }
    for k in &l.keys {
        let c = (k.rect.mid_x(), k.rect.mid_y());
        let cap = k.rect.inset(2.0, 2.0);
        svg += &format!(
            "<g transform='rotate({:.2} {:.1} {:.1})'>{}<text x='{:.1}' y='{:.1}' font-size='{:.1}' fill='#eee' text-anchor='middle' dominant-baseline='middle'>{}</text></g>\n",
            k.angle.to_degrees(),
            c.0,
            c.1,
            rect_svg(&cap, "rx='6' fill='#25282d'"),
            c.0,
            c.1,
            (cap.height * 0.4).min(16.0),
            k.key.legend()
        );
    }
    if let Some(i) = l.island {
        svg += &rect_svg(&i, "rx='20' fill='none' stroke='#e5533d' stroke-dasharray='4 3'");
    }
    if let Some(k) = l.keep_clear {
        svg += &rect_svg(&k, "fill='#e5533d' fill-opacity='0.12' stroke='#e5533d'");
    }
    for c in &cutouts {
        svg += &rect_svg(c, "rx='17' fill='#000' stroke='#555'");
    }
    for (i, b) in broken.iter().enumerate() {
        svg += &format!(
            "<text x='8' y='{:.1}' font-size='12' fill='#e5533d'>{}</text>\n",
            h + 16.0 + 18.0 * i as f64,
            b.to_string().replace('<', "&lt;")
        );
    }
    svg += "</svg>\n";
    print!("{svg}");
}
