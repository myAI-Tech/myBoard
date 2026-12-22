// Arrange.swift: moving, resizing, splitting and joining the board, and turning on trackpad
// areas in the free glass round it.
//
// Two ways in: the Arrange button (drag, pinch, Split / Join), or straight from the keys:
// hold G and H together and pull them apart or together; hold 1 and 0 and drag up or down
// (core/src/handles.rs).
//
// The core does the arranging (`arrange.rs`): this file only turns gestures into an
// `Arrangement` and saves it. Each spot of free glass can stack up to three pieces (gesture
// keys, then a square of trackpad, say); the last drop off first when there's no room. One arrangement per posture (phone sideways, Duo open, ...),
// kept in UserDefaults. It holds six numbers about the board's shape and nothing typed
// (docs/PRIVACY.md, row 6).

import SwiftUI
import UIKit

/// Saved arrangements, one per posture.
enum Arrangements {
    /// Every posture, to load them all at launch.
    static let postures: [Posture] = [.slab, .oneHanded, .duoOpen, .duoClosed, .duoThumbs, .pad]

    /// What goes on disk: the `Arrangement` record, as JSON.
    private struct Saved: Codable {
        var scale, dx, dy: Double
        var gap: Double?
        var trackpad: Bool?
        var width: Double?
        var fan: Bool?
        var joinSpace: Bool?
        var stick: Bool?
        var stickX, stickY: Double?
        /// Each spot's tile, by name ("touchBar"); missing is the default.
        var tiles: [String: String]?
        /// The pieces after each spot's first, in order, by name.
        var then: [String: [String]]?
        /// The board's mode, by name ("split").
        var mode: String?
        var height: Double?
        /// One hand's thumb (left `true`).
        var leftHand: Bool?
        /// The bubbles: what each does and where it is.
        var bubbles: [SavedBubble]?
        /// The curve and reach sliders.
        var curve, reach: Double?
        /// 2 from when the one-thumb sweep began to move where it's dragged; missing before.
        var version: Int?
    }

    private struct SavedBubble: Codable {
        var fingers: Bool
        var mods: UInt8
        var x, y: Double
    }

    /// One arrangement per posture and orientation: sideways and upright are set up apart.
    private static func key(_ p: Posture, _ wide: Bool) -> String { "arrangement.\(p).\(wide ? "wide" : "tall")" }

    static func load(_ p: Posture, wide: Bool) -> Arrangement? {
        // Saved before orientations were kept apart: the posture's one arrangement.
        let defaults = UserDefaults.standard
        guard let data = defaults.data(forKey: key(p, wide)) ?? defaults.data(forKey: "arrangement.\(p)"),
              let s = try? JSONDecoder().decode(Saved.self, from: data) else { return nil }
        // Saved before the sweep moved with a drag, its offsets were left over from a flat
        // board and did nothing; now they'd throw the sweep across the glass. Start it unmoved.
        let fresh = (s.version ?? 1) >= 2
        return Arrangement(scale: s.scale, dx: fresh ? s.dx : 0, dy: fresh ? s.dy : 0, gap: s.gap, trackpad: s.trackpad, width: s.width, fan: s.fan, joinSpace: s.joinSpace,
                           stick: s.stick, stickX: s.stickX, stickY: s.stickY,
                           tileAbove: tile(s.tiles?["above"]), tileBelow: tile(s.tiles?["below"]),
                           tileLeft: tile(s.tiles?["left"]), tileRight: tile(s.tiles?["right"]),
                           tileBetween: tile(s.tiles?["between"]),
                           thenAbove: then(s.then?["above"]), thenBelow: then(s.then?["below"]),
                           thenLeft: then(s.then?["left"]), thenRight: then(s.then?["right"]),
                           thenBetween: then(s.then?["between"]),
                           mode: BoardMode.all.first { "\($0)" == s.mode }, height: s.height,
                           leftHand: s.leftHand,
                           bubbles: (s.bubbles ?? []).map { BubbleSpec(fingers: $0.fingers, mods: $0.mods, x: $0.x, y: $0.y) },
                           curve: s.curve, reach: s.reach)
    }

    /// `nil` forgets it: the board goes back to how its file has it.
    static func save(_ a: Arrangement?, for p: Posture, wide: Bool) {
        guard let a else { return UserDefaults.standard.removeObject(forKey: key(p, wide)) }
        let s = Saved(scale: a.scale, dx: a.dx, dy: a.dy, gap: a.gap, trackpad: a.trackpad, width: a.width, fan: a.fan, joinSpace: a.joinSpace,
                      stick: a.stick, stickX: a.stickX, stickY: a.stickY,
                      tiles: [("above", a.tileAbove), ("below", a.tileBelow), ("left", a.tileLeft),
                              ("right", a.tileRight), ("between", a.tileBetween)]
                          .reduce(into: [String: String]()) { d, p in if let t = p.1 { d[p.0] = t.name } },
                      then: [("above", a.thenAbove), ("below", a.thenBelow), ("left", a.thenLeft),
                             ("right", a.thenRight), ("between", a.thenBetween)]
                          .reduce(into: [String: [String]]()) { d, p in if !p.1.isEmpty { d[p.0] = p.1.map(\.name) } },
                      mode: a.mode.map { "\($0)" }, height: a.height,
                      leftHand: a.leftHand,
                      bubbles: a.bubbles.map { SavedBubble(fingers: $0.fingers, mods: $0.mods, x: $0.x, y: $0.y) },
                      curve: a.curve, reach: a.reach, version: 2)
        UserDefaults.standard.set(try? JSONEncoder().encode(s), forKey: key(p, wide))
    }

    private static func tile(_ name: String?) -> TileKind? { TileKind.all.first { $0.name == name } }
    private static func then(_ names: [String]?) -> [TileKind] { (names ?? []).compactMap { tile($0) } }
}

extension BoardMode {
    static let all: [BoardMode] = [.bridge, .split, .oneHand, .full, .hex]
    /// What Arrange calls it.
    var title: String {
        switch self {
        case .bridge: "Bridge"
        case .split: "Split"
        case .oneHand: "One hand"
        case .full: "Full screen"
        case .hex: "Hex"
        }
    }
}

extension TileKind {
    static let all: [TileKind] = [.trackpad, .touchBar, .media, .system, .gestures, .empty]
    /// Its name on disk.
    var name: String { "\(self)" }
    /// Its symbol in the menu.
    var symbol: String {
        switch self {
        case .trackpad: "rectangle.and.hand.point.up.left"
        case .touchBar: "rectangle.topthird.inset.filled"
        case .gestures: "rectangle.3.group"
        case .media: "speaker.wave.2"
        case .system: "camera.viewfinder"
        case .empty: "square.dashed"
        }
    }
    /// What Arrange calls it.
    var title: String {
        switch self {
        case .trackpad: "Trackpad"
        case .touchBar: "Touch Bar"
        case .gestures: "Gesture keys"
        case .media: "Media keys"
        case .system: "Screenshot & system"
        case .empty: "Nothing"
        }
    }
}

extension Arrangement {
    /// How many pieces a spot can stack (core/src/tiles.rs, STACK).
    static let piecesPerSpot = 3

    /// The spot's pieces, nearest the keys first (`nil` first: the default).
    func pieces(_ spot: SpotKind) -> (first: TileKind?, then: [TileKind]) {
        switch spot {
        case .above: (tileAbove, thenAbove)
        case .below: (tileBelow, thenBelow)
        case .left: (tileLeft, thenLeft)
        case .right: (tileRight, thenRight)
        case .between: (tileBetween, thenBetween)
        }
    }

    /// This arrangement with `spot` holding `tile` first.
    func with(_ spot: SpotKind, _ tile: TileKind) -> Arrangement {
        with(spot, first: tile, then: pieces(spot).then)
    }

    /// This arrangement with piece `index` (1 or 2) of `spot` set, or taken out (`nil`).
    func with(_ spot: SpotKind, piece index: Int, _ tile: TileKind?) -> Arrangement {
        var then = pieces(spot).then
        let i = index - 1
        if let tile {
            if i < then.count { then[i] = tile } else { then.append(tile) }
        } else if i < then.count {
            then.removeSubrange(i...) // the ones after it go too: they followed it
        }
        return with(spot, first: pieces(spot).first, then: then)
    }

    fileprivate func with(_ spot: SpotKind, first: TileKind?, then: [TileKind]) -> Arrangement {
        var a = self
        switch spot {
        case .above: a.tileAbove = first; a.thenAbove = then
        case .below: a.tileBelow = first; a.thenBelow = then
        case .left: a.tileLeft = first; a.thenLeft = then
        case .right: a.tileRight = first; a.thenRight = then
        case .between: a.tileBetween = first; a.thenBetween = then
        }
        return a
    }
}

/// While arranging, the free glass is edited like the Mac's widgets: each piece in a spot
/// shows its outline and a − badge to take it out, and the + in the Arrange bar opens a palette
/// of every kind of piece, at the end of the glass away from the keys. Drag one from the
/// palette onto a spot to put it there, first by the keys; tap a row in the palette to put it
/// just above the keys.
struct ArrangeSpots: View {
    let model: KeyboardModel

    var body: some View {
        let tiles = model.picture.tiles
        ZStack(alignment: .topLeading) {
            ForEach(Array(tiles.enumerated()), id: \.offset) { i, t in
                // Which piece of its spot this is, nearest the keys first.
                let shown = tiles.filter { $0.spot == t.spot }.map(\.tile)
                let index = tiles[..<i].filter { $0.spot == t.spot }.count
                piece(t, index: index, shown: shown)
            }
            if model.showPalette { palette }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }

    /// One piece: outlined, named, with a − badge, and a place to drop a new one.
    private func piece(_ t: TileView, index: Int, shown: [TileKind]) -> some View {
        let rect = t.frame.rect.insetBy(dx: 4, dy: 4)
        let shape = RoundedRectangle(cornerRadius: 12)
        let empty = t.tile == .empty
        return shape
            .fill(.white.opacity(empty ? 0.03 : 0.07))
            .overlay(shape.strokeBorder(Color(model.look.accent).opacity(0.6), style: StrokeStyle(lineWidth: 1, dash: [5, 4])))
            .overlay {
                Label(empty ? "Drop a piece here" : t.tile.title, systemImage: t.tile.symbol)
                    .font(.caption.bold())
                    .lineLimit(1).minimumScaleFactor(0.6)
                    .padding(6)
            }
            .overlay(alignment: .topLeading) {
                if !empty {
                    Button { model.arrange(model.arrangement.removing(index, from: t.spot, shown: shown)) } label: {
                        Image(systemName: "minus")
                            .font(.system(size: 12, weight: .bold))
                            .frame(width: 24, height: 24)
                            .background(Circle().fill(Color(white: 0.3)))
                            .overlay(Circle().strokeBorder(.black.opacity(0.4), lineWidth: 1))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Remove \(t.tile.title)")
                    .offset(x: -8, y: -8)
                }
            }
            .contentShape(shape)
            .dropDestination(for: String.self) { names, _ in
                guard let kind = names.first.flatMap(TileKind.named) else { return false }
                model.arrange(model.arrangement.adding(kind, to: t.spot))
                return true
            }
            .place(rect)
    }

    /// Every kind of piece, along the bottom: drag one onto a spot, or tap a row.
    private var palette: some View {
        let area = model.picture.area.rect
        let kinds = TileKind.all.filter { $0 != .empty }
        // As wide as its pieces, or the glass (then it scrolls).
        let width = min(area.width - 24, CGFloat(kinds.count) * 90 + 14)
        return ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 14) {
                ForEach(kinds, id: \.self) { kind in
                    let isRow = buttonRows().contains(kind)
                    let on = isRow && hasRow(arrangement: model.arrangement, row: kind)
                    VStack(spacing: 4) {
                        Image(systemName: kind.symbol)
                            .font(.system(size: 18))
                            .frame(width: 46, height: 46)
                            .background(Circle().fill(on ? Color(model.look.accent) : .white.opacity(0.12)))
                            .foregroundStyle(on ? .black : .white)
                        Text(kind.title).font(.caption2).lineLimit(1)
                    }
                    .frame(width: 76)
                    .contentShape(Rectangle())
                    .onTapGesture {
                        if isRow { model.arrange(withRow(arrangement: model.arrangement, row: kind, on: !on)) }
                    }
                    .draggable(kind.name) {
                        Image(systemName: kind.symbol).font(.title2).padding(12)
                            .background(.ultraThinMaterial, in: Circle())
                    }
                    .accessibilityLabel(kind.title)
                    .accessibilityValue(isRow ? (on ? "On" : "Off") : "")
                }
            }
            .padding(.horizontal, 14).padding(.vertical, 10)
        }
        .frame(width: max(0, width))
        .background(.ultraThinMaterial, in: Capsule())
        .overlay(Capsule().strokeBorder(.white.opacity(0.12), lineWidth: 1))
        .environment(\.colorScheme, .dark)
        // At the end of the glass away from the keys, so it doesn't cover them or their handles.
        .position(x: area.midX, y: model.picture.board.rect.midY > area.midY ? area.minY + 110 : area.maxY - 52)
    }
}

extension TileKind {
    /// The kind with this `name` ("touchBar").
    static func named(_ name: String) -> TileKind? { all.first { $0.name == name } }
}

extension Arrangement {
    /// The spot's pieces as saved, nearest the keys first.
    func stack(_ spot: SpotKind) -> [TileKind] {
        let (first, then) = pieces(spot)
        return (first.map { [$0] } ?? []) + then
    }

    /// `kind` put first in `spot` (out of anywhere else in it); a full spot loses its last piece.
    /// A row of buttons (Touch Bar, media...) is in one place at a time: put somewhere new, it
    /// leaves the spot it was in. (Trackpads can be in as many as you like.)
    func adding(_ kind: TileKind, to spot: SpotKind) -> Arrangement {
        var a = self
        if kind != .trackpad && kind != .empty {
            for other in [SpotKind.above, .below, .left, .right, .between] where other != spot {
                let kept = a.stack(other).filter { $0 != kind }
                if kept.count != a.stack(other).count {
                    a = a.with(other, first: kept.first, then: Array(kept.dropFirst()))
                }
            }
        }
        let rest = a.stack(spot).filter { $0 != .empty && $0 != kind }
        let list = Array(([kind] + rest).prefix(Arrangement.piecesPerSpot))
        return a.with(spot, first: list.first, then: Array(list.dropFirst()))
    }

    /// Piece `index` of `spot` taken out. `shown` is what's on screen there, used when the spot
    /// has nothing saved (it shows the default). With nothing left, the spot is left empty
    /// rather than going back to the default trackpad.
    func removing(_ index: Int, from spot: SpotKind, shown: [TileKind]) -> Arrangement {
        var list = stack(spot).isEmpty ? shown : stack(spot)
        if index < list.count { list.remove(at: index) }
        return with(spot, first: list.first ?? .empty, then: Array(list.dropFirst()))
    }
}

extension Arrangement {
    /// As the board file has it.
    static let asDesigned = Arrangement(scale: 1, dx: 0, dy: 0, gap: nil, trackpad: nil, width: nil, fan: nil, joinSpace: nil,
                                       stick: nil, stickX: nil, stickY: nil, tileAbove: nil, tileBelow: nil,
                                       tileLeft: nil, tileRight: nil, tileBetween: nil, mode: nil, height: nil)
}

/// Laid over the board while arranging, instead of the touch surface: one finger drags the
/// board (or the stick, if it starts on it), two fingers pinch it bigger or smaller (and drag
/// it too). Nothing is typed meanwhile.
///
/// UIKit's pan and pinch recognizers, running together: SwiftUI's drag gesture claimed the
/// first finger and the pinch never started.
struct ArrangeSurface: UIViewRepresentable {
    let model: KeyboardModel

    func makeCoordinator() -> Arranger { Arranger(model: model) }

    func makeUIView(context: Context) -> UIView {
        let v = UIView()
        v.backgroundColor = .clear
        let pan = UIPanGestureRecognizer(target: context.coordinator, action: #selector(Arranger.pan(_:)))
        let pinch = UIPinchGestureRecognizer(target: context.coordinator, action: #selector(Arranger.pinch(_:)))
        for g in [pan, pinch] as [UIGestureRecognizer] {
            g.delegate = context.coordinator
            v.addGestureRecognizer(g)
        }
        return v
    }

    func updateUIView(_ v: UIView, context: Context) {}

    /// Turns the two gestures into one `Arrangement`, from where the board was when they began.
    final class Arranger: NSObject, UIGestureRecognizerDelegate {
        let model: KeyboardModel
        /// The arrangement and the board's centre when the first gesture began.
        private var start: (Arrangement, CGPoint)?
        private var move = CGSize.zero
        private var zoom = 1.0
        /// Gestures still going.
        private var active = 0
        /// This drag began on the stick: it moves the stick, not the board.
        private var draggingStick = false
        /// This drag began on a bubble (its index): it moves that bubble.
        private var draggingBubble: Int?
        /// This drag began on one of the outline's handles: which side (-1 left or top, 1
        /// right or bottom, 0 neither), and the arrangement and board when it began.
        private var handle: (x: CGFloat, y: CGFloat, from: Arrangement, board: CGRect)?

        init(model: KeyboardModel) { self.model = model }

        func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
            true
        }

        @objc func pan(_ g: UIPanGestureRecognizer) {
            let at = g.location(in: g.view)
            if g.state == .began, active == 0,
               let i = model.picture.bubbles.firstIndex(where: { $0.frame.rect.insetBy(dx: -8, dy: -8).contains(at) }) {
                draggingBubble = i
            } else if g.state == .began, active == 0, let stick = model.picture.stick?.rect,
               stick.insetBy(dx: -12, dy: -12).contains(at) {
                draggingStick = true
            } else if g.state == .began, active == 0, let side = ArrangeOutline.handle(at: at, model.picture) {
                handle = (side.x, side.y, model.arrangement, model.picture.board.rect)
            }
            if let h = handle {
                if [.began, .changed].contains(g.state) {
                    model.arrange(Self.pulled(h, by: g.translation(in: g.view), area: model.picture.area.rect))
                } else {
                    handle = nil
                }
                return
            }
            if let i = draggingBubble {
                if [.began, .changed].contains(g.state) {
                    // Saved as shares of the glass, like the stick.
                    let area = model.picture.area.rect
                    guard area.width > 0, area.height > 0, i < model.arrangement.bubbles.count else { return }
                    model.arrange(with: {
                        $0.bubbles[i].x = (at.x - area.minX) / area.width
                        $0.bubbles[i].y = (at.y - area.minY) / area.height
                    })
                } else {
                    draggingBubble = nil
                }
                return
            }
            if draggingStick {
                if [.began, .changed].contains(g.state) {
                    // Saved as shares of the glass, so it stays put when the screen turns.
                    let area = model.picture.area.rect
                    guard area.width > 0, area.height > 0 else { return }
                    let (x, y) = ((at.x - area.minX) / area.width, (at.y - area.minY) / area.height)
                    model.arrange(with: { $0.stick = true; $0.stickX = x; $0.stickY = y })
                } else {
                    draggingStick = false
                }
                return
            }
            let t = g.translation(in: g.view)
            follow(g.state) { self.move = CGSize(width: t.x, height: t.y) }
        }

        @objc func pinch(_ g: UIPinchGestureRecognizer) {
            if draggingStick || draggingBubble != nil || handle != nil { return }
            follow(g.state) { self.zoom = g.scale }
        }

        private func follow(_ state: UIGestureRecognizer.State, _ update: () -> Void) {
            switch state {
            case .began:
                if active == 0 {
                    let board = model.picture.board.rect
                    start = (model.arrangement, CGPoint(x: board.midX, y: board.midY))
                    move = .zero
                    zoom = 1
                }
                active += 1
                update()
            case .changed:
                update()
            default: // ended, cancelled, failed
                active = max(0, active - 1)
                if active == 0 { settle(); return }
            }
            guard let (a, _) = start else { return }
            var next = a
            next.dx = a.dx + move.width
            next.dy = a.dy + move.height
            next.scale = min(1, max(0.5, a.scale * zoom))
            // Moved or sized by hand: no longer one of the modes (One hand stays: it's a shape,
            // and its sweep moves where it's dragged).
            next.mode = a.mode == .oneHand ? .oneHand : nil
            model.arrange(next)
        }

        /// The arrangement with a handle pulled `by` this far: a side handle makes the keys wider
        /// or taller, a corner handle both, and the side across from it stays put. For the
        /// one-handed sweep (which places itself), across changes its reach and up its height.
        static func pulled(_ h: (x: CGFloat, y: CGFloat, from: Arrangement, board: CGRect), by t: CGPoint,
                           area: CGRect) -> Arrangement {
            let (a, b) = (h.from, h.board)
            guard b.width > 1, b.height > 1 else { return a }
            var next = a
            let wider = h.x * t.x // outwards is positive, on either side
            let taller = h.y * t.y
            let sweep = area.height > area.width && (a.fan == true || a.mode == .oneHand || a.mode == nil)
            if h.x != 0 {
                if sweep {
                    next.reach = min(1, max(0.5, (a.reach ?? 0.97) + wider / area.width))
                } else {
                    next.width = max(0.6, (a.width ?? 1) * (b.width + wider) / b.width)
                    next.dx = a.dx + h.x * wider / 2
                }
            }
            if h.y != 0 {
                next.height = max(0.6, (a.height ?? 1) * (b.height + taller) / b.height)
                next.dy = a.dy + h.y * taller / 2
            }
            next.mode = a.mode == .oneHand ? .oneHand : nil
            return next
        }

        /// The core keeps the board on screen, so a drag past the edge stops there. Save where
        /// the board really went, so dragging back moves it straight away.
        private func settle() {
            guard let (a, centre) = start else { return }
            start = nil
            let board = model.picture.board.rect
            var done = model.arrangement
            done.dx = a.dx + board.midX - centre.x
            done.dy = a.dy + board.midY - centre.y
            model.arrange(done)
        }
    }
}

/// The board's outline while arranging, so it's clear the keys are being arranged.
///
/// While arranging it carries handles, like a photo being cropped: one in the middle of each
/// side (wider, taller) and one at each corner (both). Drag inside it to move the board;
/// pinch for a quick size.
struct ArrangeOutline: View {
    let model: KeyboardModel
    var handles = false

    /// The outline: just outside the keys, but kept on the glass (a full-size board reaches
    /// its edges).
    static func outline(_ pic: Picture) -> CGRect {
        pic.board.rect.insetBy(dx: -8, dy: -8).intersection(pic.area.rect)
    }

    /// Each handle: where it is, and which sides it pulls (-1 left or top, 1 right or bottom).
    static func handles(_ pic: Picture) -> [(at: CGPoint, x: CGFloat, y: CGFloat)] {
        let r = outline(pic)
        let sides: [(CGFloat, CGFloat)] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)]
        return sides.map { side in
            let (x, y) = side
            return (at: CGPoint(x: r.midX + x * r.width / 2, y: r.midY + y * r.height / 2), x: x, y: y)
        }
    }

    /// The handle under a finger at `p` (within a fingertip of it), if any.
    static func handle(at p: CGPoint, _ pic: Picture) -> (x: CGFloat, y: CGFloat)? {
        let distance = { (h: (at: CGPoint, x: CGFloat, y: CGFloat)) in hypot(h.at.x - p.x, h.at.y - p.y) }
        guard let nearest = handles(pic).min(by: { distance($0) < distance($1) }), distance(nearest) < 28 else { return nil }
        return (nearest.x, nearest.y)
    }

    var body: some View {
        let outline = Self.outline(model.picture)
        let accent = Color(model.look.accent)
        ZStack(alignment: .topLeading) {
            RoundedRectangle(cornerRadius: model.picture.pitch * 0.25)
                .strokeBorder(accent, style: StrokeStyle(lineWidth: 1.5, dash: [6, 4]))
                .frame(width: max(0, outline.width), height: max(0, outline.height))
                .position(x: outline.midX, y: outline.midY)
            if handles {
                ForEach(Array(Self.handles(model.picture).enumerated()), id: \.offset) { _, h in
                    // Corners round; sides a short bar along the side.
                    let corner = h.x != 0 && h.y != 0
                    RoundedRectangle(cornerRadius: 5)
                        .fill(.white)
                        .overlay(RoundedRectangle(cornerRadius: 5).strokeBorder(accent, lineWidth: 2))
                        .frame(width: corner ? 18 : (h.x == 0 ? 34 : 10), height: corner ? 18 : (h.y == 0 ? 34 : 10))
                        .shadow(color: .black.opacity(0.4), radius: 3)
                        .position(h.at)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .allowsHitTesting(false)
    }
}

/// The top bar while arranging: split or join, the thumb arc, the stick, trackpad areas, reset
/// and done.
struct ArrangeBar: View {
    let model: KeyboardModel

    var body: some View {
        let pic = model.picture
        // The switches live in one menu, so the bar fits upright as well as sideways.
        HStack(spacing: 16) {
            Text("Drag to move, pull a handle to size").foregroundStyle(.secondary)
                .lineLimit(1).minimumScaleFactor(0.6)
            Spacer(minLength: 4)
            // Free: a plain flat board that goes and sizes wherever it's dragged, out of any
            // style (the sweep, Hex). Tap again for the style it had.
            Button { model.toggleFreeEdit() } label: {
                Image(systemName: "arrow.up.and.down.and.arrow.left.and.right")
                    .padding(6)
                    .background(Circle().fill(model.freeEdit ? Color(model.look.accent) : .white.opacity(0.12)))
                    .foregroundStyle(model.freeEdit ? .black : .white)
            }
            .accessibilityLabel("Free edit")
            .accessibilityValue(model.freeEdit ? "On" : "Off")
            // The pieces to add, like the widget gallery's +: hidden until wanted, so it never
            // covers what's being edited.
            Button { model.showPalette.toggle() } label: {
                Image(systemName: model.showPalette ? "xmark" : "plus")
                    .padding(6)
                    .background(Circle().fill(.white.opacity(0.12)))
            }
            .accessibilityLabel(model.showPalette ? "Hide pieces" : "Add a piece")
            Menu {
                // The four modes first: the quick choice. Moving or sizing by hand after leaves it.
                Picker("Mode", selection: Binding(
                    get: { model.arrangement.mode },
                    set: { m in model.arrange(with: { $0.mode = m; $0.dx = 0; $0.dy = 0 }) })) {
                    ForEach(BoardMode.all, id: \.self) { Text($0.title).tag(Optional($0)) }
                }
                .pickerStyle(.inline) // a checkmark on the mode in use
                Divider()
                // A board in one block has no halves to split.
                if let gap = pic.gap {
                    Button(gap > 0.25 ? "Join halves" : "Split halves") {
                        model.arrange(with: { $0.gap = gap > 0.25 ? 0 : 1 })
                    }
                }
                // Upright, the arc is one sweep round one thumb (core/src/arrange.rs).
                let upright = pic.area.height > pic.area.width
                Toggle(upright ? "One-thumb sweep" : "Thumb arc", isOn: Binding(
                    get: { model.arrangement.fan ?? false },
                    set: { on in model.arrange(with: { $0.fan = on ? true : nil }) }))
                // With the arc, one space bar along the bottom, or one under each thumb. (Across
                // the open Duo's hinge it's always one each.)
                if model.arrangement.fan == true {
                    Toggle("One space bar", isOn: Binding(
                        get: { model.arrangement.joinSpace ?? false },
                        set: { on in model.arrange(with: { $0.joinSpace = on ? true : nil }) }))
                }
                Toggle("Pointing stick", isOn: Binding(
                    get: { model.picture.stick != nil },
                    set: { on in model.arrange(with: { $0.stick = on }) }))
                Toggle("Trackpad areas", isOn: Binding(
                    get: { model.arrangement.trackpad ?? !model.picture.trackpad.isEmpty },
                    set: { on in model.arrange(with: { $0.trackpad = on }) }))
                Divider()
                Button("Reset", role: .destructive) { model.resetArrangement() }
            } label: {
                Label("Shape", systemImage: "slider.horizontal.3")
            }
            .fixedSize()
            Button("Done") { model.arranging = false; model.showPalette = false }.bold().fixedSize()
        }
    }
}

/// The control centre's Arrange tab: the board's mode as round toggles, its switches, and
/// the way into moving, sizing and editing the pieces by hand. The same settings as the
/// Arrange bar's Shape menu.
struct ArrangeTab: View {
    let model: KeyboardModel
    let close: () -> Void

    var body: some View {
        let pic = model.picture
        let accent = Color(model.look.accent)
        let upright = pic.area.height > pic.area.width
        VStack(alignment: .leading, spacing: 16) {
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 76), spacing: 10)], spacing: 14) {
                ForEach(BoardMode.all, id: \.self) { mode in
                    RoundToggle(title: mode.title, symbol: mode.symbol, on: model.arrangement.mode == mode, accent: accent) {
                        model.arrange(with: { $0.mode = $0.mode == mode ? nil : mode; $0.dx = 0; $0.dy = 0 })
                    }
                }
            }
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 76), spacing: 10)], spacing: 14) {
                // Upright, the arc is one sweep round one thumb (core/src/arrange.rs).
                RoundToggle(title: upright ? "Thumb sweep" : "Thumb arc", symbol: "hand.point.up.braille",
                            on: model.arrangement.fan ?? false, accent: accent) {
                    model.arrange(with: { $0.fan = ($0.fan ?? false) ? nil : true })
                }
                RoundToggle(title: "Stick", symbol: "smallcircle.filled.circle", on: pic.stick != nil, accent: accent) {
                    model.arrange(with: { $0.stick = pic.stick == nil })
                }
                let pads = model.arrangement.trackpad ?? !pic.trackpad.isEmpty
                RoundToggle(title: "Trackpads", symbol: "rectangle.and.hand.point.up.left", on: pads, accent: accent) {
                    model.arrange(with: { $0.trackpad = !pads })
                }
                if let gap = pic.gap {
                    RoundToggle(title: gap > 0.25 ? "Join" : "Split", symbol: "rectangle.split.2x1",
                                on: gap > 0.25, accent: accent) {
                        model.arrange(with: { $0.gap = gap > 0.25 ? 0 : 1 })
                    }
                }
            }
            // The arc's shape: how far rows bend round the thumb, and (upright, one thumb)
            // how far across the sweep reaches. Shorter is easier to reach.
            if model.arrangement.fan == true || model.arrangement.mode == .oneHand || upright {
                VStack(alignment: .leading, spacing: 6) {
                    ArcSlider(title: "Curve", symbol: "point.topleft.down.to.point.bottomright.curvepath",
                              value: model.arrangement.curve ?? 0.55, range: 0...1) { v in
                        model.arrange(with: { $0.curve = v })
                    }
                    if upright {
                        ArcSlider(title: "Reach", symbol: "hand.point.up.left", value: model.arrangement.reach ?? 0.97,
                                  range: 0.5...1) { v in
                            model.arrange(with: { $0.reach = v })
                        }
                    }
                }
            }
            VStack(spacing: 8) {
                Button { model.arranging = true; close() } label: {
                    Pill(symbol: "arrow.up.and.down.and.arrow.left.and.right", title: "Move, size and pieces", detail: "On the glass")
                }
                Button(role: .destructive) { model.resetArrangement() } label: {
                    Pill(symbol: "arrow.counterclockwise", title: "Reset", detail: "As designed")
                }
            }
            .buttonStyle(.plain)
        }
    }
}

extension BoardMode {
    /// Its symbol in the control centre.
    var symbol: String {
        switch self {
        case .bridge: "keyboard"
        case .split: "rectangle.split.2x1"
        case .oneHand: "hand.raised"
        case .full: "arrow.up.left.and.arrow.down.right"
        case .hex: "hexagon"
        }
    }
}

/// A slider in a pill, its icon and name on the left: the arc's curve and reach. Changes as
/// it's dragged, so the board follows the finger.
struct ArcSlider: View {
    let title: String
    let symbol: String
    let value: Double
    let range: ClosedRange<Double>
    let set: (Double) -> Void

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: symbol).frame(width: 22)
            Text(title).frame(width: 52, alignment: .leading)
            Slider(value: Binding(get: { value }, set: set), in: range)
        }
        .font(.callout)
        .padding(.horizontal, 14).padding(.vertical, 6)
        .background(.white.opacity(0.08), in: Capsule())
    }
}
