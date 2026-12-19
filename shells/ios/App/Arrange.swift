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
        /// One hand's thumb (left `true`), and where the island was dragged.
        var leftHand: Bool?
        var islandX, islandY: Double?
    }

    /// One arrangement per posture and orientation: sideways and upright are set up apart.
    private static func key(_ p: Posture, _ wide: Bool) -> String { "arrangement.\(p).\(wide ? "wide" : "tall")" }

    static func load(_ p: Posture, wide: Bool) -> Arrangement? {
        // Saved before orientations were kept apart: the posture's one arrangement.
        let defaults = UserDefaults.standard
        guard let data = defaults.data(forKey: key(p, wide)) ?? defaults.data(forKey: "arrangement.\(p)"),
              let s = try? JSONDecoder().decode(Saved.self, from: data) else { return nil }
        return Arrangement(scale: s.scale, dx: s.dx, dy: s.dy, gap: s.gap, trackpad: s.trackpad, width: s.width, fan: s.fan, joinSpace: s.joinSpace,
                           stick: s.stick, stickX: s.stickX, stickY: s.stickY,
                           tileAbove: tile(s.tiles?["above"]), tileBelow: tile(s.tiles?["below"]),
                           tileLeft: tile(s.tiles?["left"]), tileRight: tile(s.tiles?["right"]),
                           tileBetween: tile(s.tiles?["between"]),
                           thenAbove: then(s.then?["above"]), thenBelow: then(s.then?["below"]),
                           thenLeft: then(s.then?["left"]), thenRight: then(s.then?["right"]),
                           thenBetween: then(s.then?["between"]),
                           mode: BoardMode.all.first { "\($0)" == s.mode }, height: s.height,
                           leftHand: s.leftHand, islandX: s.islandX, islandY: s.islandY)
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
                      leftHand: a.leftHand, islandX: a.islandX, islandY: a.islandY)
        UserDefaults.standard.set(try? JSONEncoder().encode(s), forKey: key(p, wide))
    }

    private static func tile(_ name: String?) -> TileKind? { TileKind.all.first { $0.name == name } }
    private static func then(_ names: [String]?) -> [TileKind] { (names ?? []).compactMap { tile($0) } }
}

extension BoardMode {
    static let all: [BoardMode] = [.bridge, .split, .oneHand, .full]
    /// What Arrange calls it.
    var title: String {
        switch self {
        case .bridge: "Bridge"
        case .split: "Split"
        case .oneHand: "One hand"
        case .full: "Full screen"
        }
    }
}

extension TileKind {
    static let all: [TileKind] = [.trackpad, .touchBar, .media, .gestures, .empty]
    /// Its name on disk.
    var name: String { "\(self)" }
    /// Its symbol in the menu.
    var symbol: String {
        switch self {
        case .trackpad: "rectangle.and.hand.point.up.left"
        case .touchBar: "rectangle.topthird.inset.filled"
        case .gestures: "rectangle.3.group"
        case .media: "speaker.wave.2"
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

    private func with(_ spot: SpotKind, first: TileKind?, then: [TileKind]) -> Arrangement {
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

/// While arranging: a chip on each spot of free glass, to choose what goes there.
struct ArrangeSpots: View {
    let model: KeyboardModel

    var body: some View {
        ZStack(alignment: .topLeading) {
            // One chip a spot (a deep spot's leftover glass is part of the same spot).
            let tiles = model.picture.tiles
            let firsts = tiles.enumerated().filter { e in !tiles[..<e.offset].contains { $0.spot == e.element.spot } }
                .map(\.element)
            ForEach(Array(firsts.enumerated()), id: \.offset) { _, t in
                Menu {
                    let a = model.arrangement
                    let (_, then) = a.pieces(t.spot)
                    Section("First, by the keys") {
                        ForEach(TileKind.all, id: \.self) { kind in
                            Button { model.arrange(a.with(t.spot, kind)) } label: {
                                if kind == t.tile { Label(kind.title, systemImage: "checkmark") } else { Text(kind.title) }
                            }
                        }
                    }
                    // Then up to two more, further from the keys. The last ones drop off first
                    // when the screen is small.
                    ForEach(1..<Arrangement.piecesPerSpot, id: \.self) { i in
                        if i - 1 <= then.count {
                            Menu(i - 1 < then.count ? "Then: \(then[i - 1].title)" : "Then…") {
                                ForEach(TileKind.all.filter { $0 != .empty }, id: \.self) { kind in
                                    Button(kind.title) { model.arrange(a.with(t.spot, piece: i, kind)) }
                                }
                                if i - 1 < then.count {
                                    Button("Remove", role: .destructive) { model.arrange(a.with(t.spot, piece: i, nil)) }
                                }
                            }
                        }
                    }
                } label: {
                    Label(t.tile.title, systemImage: "square.grid.2x2")
                        .font(.caption.bold())
                        .padding(.horizontal, 10).padding(.vertical, 6)
                        .background(.ultraThinMaterial, in: Capsule())
                }
                .fixedSize()
                .position(x: t.frame.rect.midX, y: t.frame.rect.midY)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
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

        init(model: KeyboardModel) { self.model = model }

        func gestureRecognizer(_ g: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
            true
        }

        @objc func pan(_ g: UIPanGestureRecognizer) {
            let at = g.location(in: g.view)
            if g.state == .began, active == 0, let stick = model.picture.stick?.rect,
               stick.insetBy(dx: -12, dy: -12).contains(at) {
                draggingStick = true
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
            if draggingStick { return }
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
            next.mode = nil // moved or sized by hand: no longer one of the modes
            model.arrange(next)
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
struct ArrangeOutline: View {
    let model: KeyboardModel

    var body: some View {
        // Just outside the keys, but kept on the glass: a full-size board reaches its edges.
        let outline = model.picture.board.rect.insetBy(dx: -8, dy: -8).intersection(model.picture.area.rect)
        RoundedRectangle(cornerRadius: model.picture.pitch * 0.25)
            .strokeBorder(Color(model.look.accent), style: StrokeStyle(lineWidth: 1.5, dash: [6, 4]))
            .frame(width: max(0, outline.width), height: max(0, outline.height))
            .position(x: outline.midX, y: outline.midY)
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
            Text("Drag to move, pinch to resize").foregroundStyle(.secondary)
                .lineLimit(1).minimumScaleFactor(0.6)
            Spacer(minLength: 4)
            Menu {
                // The four modes first: the quick choice. Moving or sizing by hand after leaves it.
                Picker("Mode", selection: Binding(
                    get: { model.arrangement.mode },
                    set: { m in model.arrange(with: { $0.mode = m }) })) {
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
                Toggle("Thumb arc", isOn: Binding(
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
            Button("Done") { model.arranging = false }.bold().fixedSize()
        }
    }
}
