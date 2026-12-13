// KeyLayout.swift: where every key goes, as a pure function of the screen.
//
// `KeyboardLayout.compute` takes the screen's rectangle, the hinge (if any), the kind of device
// and a few settings, and returns a frame for every key plus the other touch areas (the hinge
// strip, the trackpad area, the click buttons, the top bar). It reads the keys from a
// declarative table (`KeyTable`): two halves, five rows each, every key a column and a width in
// key units. All keys share one pitch (the distance from one key to the next), capped at 19 mm
// and as big as the screen allows.
//
// - iPhone Duo laid flat, hinge running top to bottom: the left half on the left panel and the
//   right half on the right one, each against the hinge. The hinge strip between them is the
//   trackpad strip.
// - Duo with the hinge across (top and bottom panels): the split board on the bottom panel, the
//   top one a trackpad (and a hint to turn sideways).
// - A plain iPhone or iPad held sideways: the full-width split board along the bottom, the gap
//   down its middle a trackpad strip, the space above it a trackpad.
// - Held upright (portrait): one-handed. The board, unsplit and with taller keys, takes 75% of
//   the width, docked left or right; the other 25% is the trackpad. (An iPad in portrait may
//   use the bottom-half board instead, if one-handed is off.)
//
// Layer: Core. Map: Docs/ENGINE.md. Style: Docs/SWIFT_FOR_FP.md.
// Key types: KeySlot, KeyTable, KeyFrame, KeyboardLayout, TouchZone.

import CoreGraphics
import Foundation

/// One key in the table: its column (key units from the half's left edge) and width.
struct KeySlot: Equatable {
    var key: KeyID
    var col: Double
    var width: Double = 1
    /// 0: the whole slot. 1: its top half, 2: its bottom half (the MacBook's stacked up and down
    /// arrows). 3: its left half, 4: its right half (left and right side by side).
    var part = 0
}

enum KeyHalf: Equatable { case left, right }

/// The board, as Sean sketched it: two halves of five rows, six key units wide each.
enum KeyTable {
    static let columns = 6.0
    static let rows = 5

    /// Builds a row from keys in order, starting at `from`, each 1 unit unless given.
    private static func row(_ from: Double, _ keys: [(KeyID, Double)]) -> [KeySlot] {
        var col = from
        return keys.map { k, w in defer { col += w }; return KeySlot(key: k, col: col, width: w) }
    }
    private static func ones(_ keys: KeyID...) -> [(KeyID, Double)] { keys.map { ($0, 1) } }

    // Every row of each half is exactly six units, so both halves end flush. Punctuation that
    // doesn't fit (` - = [ ] \\) is on the Sym layer; the arrows are an inverted T with up and down
    // stacked in one slot, as on a MacBook.
    static let left: [[KeySlot]] = [
        row(0, ones(.esc, .n1, .n2, .n3, .n4, .n5)),
        row(0, ones(.tab, .q, .w, .e, .r, .t)),
        row(0, ones(.sym, .a, .s, .d, .f, .g)),
        row(0, [(.shift, 2)] + ones(.z, .x, .c, .v)),
        row(0, ones(.ctrl, .alt, .cmd) + [(.space, 3)]),
    ]

    static let right: [[KeySlot]] = [
        row(0, ones(.n6, .n7, .n8, .n9, .n0, .backspace)),
        row(0, ones(.y, .u, .i, .o, .p, .quote)),
        row(0, ones(.h, .j, .k, .l) + [(.enter, 2)]),
        row(0, ones(.b, .n, .m, .comma, .period, .slash)),
        arrows,
    ]

    /// Space (as wide as the left half's) and the inverted-T arrows.
    private static let arrows: [KeySlot] = [
        KeySlot(key: .space, col: 0, width: 3), KeySlot(key: .left, col: 3),
        KeySlot(key: .up, col: 4, part: 1), KeySlot(key: .down, col: 4, part: 2), KeySlot(key: .right, col: 5),
    ]

    /// Every key on the board (space appears in both halves).
    static var allKeys: Set<KeyID> { Set((left + right).flatMap { $0.map(\.key) }) }

    /// The compact board (closed Duo): no number row. Backspace moves to the end of the top
    /// letter row; the digits and Esc are on the 123 layer (its key replaces Cmd's neighbour).
    static let compactLeft: [[KeySlot]] = Array(left.dropFirst(1).dropLast()) + [
        row(0, ones(.num, .ctrl, .alt, .cmd) + [(.space, 2)]),
    ]
    /// The closed Duo's full board: the same left half; on the right the arrows run down the
    /// edge under backspace and the bottom row is one long space bar, so the corner where the
    /// camera can sit holds no small key. ' ; / are on the Sym layer.
    static let closedRight: [[KeySlot]] = [
        row(0, ones(.n6, .n7, .n8, .n9, .n0, .backspace)),
        row(0, ones(.y, .u, .i, .o, .p, .up)),
        row(0, ones(.h, .j, .k, .l, .enter)) + [KeySlot(key: .left, col: 5, part: 3), KeySlot(key: .right, col: 5, part: 4)],
        row(0, ones(.b, .n, .m, .comma, .period, .down)),
        [KeySlot(key: .space, col: 0, width: 6)],
    ]
    static var closedKeys: Set<KeyID> { Set((left + closedRight).flatMap { $0.map(\.key) }) }

    /// The arrows run down the right edge under backspace (↑, then ← →, then ↓), so the bottom
    /// row is all space bar and the bottom-right corner (where the closed Duo's camera can sit)
    /// holds only the down arrow. ; ' / are on the Sym layer.
    static let compactRight: [[KeySlot]] = [
        row(0, ones(.y, .u, .i, .o, .p, .backspace)),
        row(0, ones(.h, .j, .k, .l, .enter, .up)),
        row(0, ones(.b, .n, .m, .comma, .period)) + [KeySlot(key: .left, col: 5, part: 3), KeySlot(key: .right, col: 5, part: 4)],
        [KeySlot(key: .space, col: 0, width: 5), KeySlot(key: .down, col: 5)],
    ]
    static var compactKeys: Set<KeyID> { Set((compactLeft + compactRight).flatMap { $0.map(\.key) }) }
}

/// A key placed on screen.
struct KeyFrame: Equatable {
    var key: KeyID
    var rect: CGRect
    var half: KeyHalf
}

enum DeviceClass: Equatable {
    case duo, phone, pad
    /// The Duo folded shut: its smaller, wider outer screen.
    case duoClosed
}

/// Which side the one-handed board docks to.
enum KeyDock: String, Equatable, CaseIterable { case left, right }

/// What a touch landed on.
enum TouchZone: Equatable {
    case key(KeyID)
    /// Between keys or in the board's margins; `nearest` is a key within reach, for a tap that
    /// just missed.
    case gap(nearest: KeyID?)
    case hinge
    /// The trackpad strip down the middle of a split board.
    case strip
    case trackArea
    case leftClick
    case rightClick
    /// The top bar's own buttons (SwiftUI handles those).
    case topBar
}

struct KeyboardLayout: Equatable {
    var keys: [KeyFrame] = []
    var hinge: CGRect?
    /// The trackpad strip in the split board's middle gap (slabs held sideways).
    var strip: CGRect?
    var trackArea: CGRect?
    /// One-handed (portrait) layout, docked to this side.
    var dock: KeyDock?
    /// The compact board (no number row; digits on the 123 layer).
    var compact = false
    /// Where each top-bar control goes.
    var bar = TopBar()
    /// The posture, and the size it was laid out at (its share of the space).
    var posture: KeysPosture = .slab
    var size: Double = 0.75
    /// Everything under the top bar.
    var body: CGRect = .zero
    /// The grabber on the board's edge that resizes it.
    var handle: CGRect = .zero

    /// The board's outline (all its keys).
    var boardRectAll: CGRect { keys.reduce(CGRect.null) { $0.union($1.rect) } }

    /// The grabber: a pill on the board's top edge (or its inner edge, one-handed).
    static func handleRect(_ l: KeyboardLayout) -> CGRect {
        let b = l.boardRectAll
        guard !b.isNull else { return .zero }
        if l.posture.resizesWidth {
            let x = l.dock == .left ? b.maxX + 4 : b.minX - 18
            return CGRect(x: x, y: b.midY - 32, width: 14, height: 64)
        }
        return CGRect(x: b.midX - 32, y: b.minY - 16, width: 64, height: 14)
    }

    /// Pure: the size a grabber dragged to `p` asks for (before snapping).
    func size(forHandleAt p: CGPoint) -> Double {
        guard body.width > 0, body.height > 0 else { return size }
        if posture.resizesWidth {
            let w = dock == .left ? p.x - body.minX : body.maxX - p.x
            return Double(w / body.width)
        }
        return Double((body.maxY - p.y) / body.height)
    }
    var topBar: CGRect = .zero
    var leftClick: CGRect = .zero
    var rightClick: CGRect = .zero
    /// Key pitch, points.
    var pitch: CGFloat = 0
    /// A hint to show (e.g. turn the Duo sideways).
    var note: String?

    static let topBarHeight: CGFloat = 54
    static let maxPitchMM = 19.0
    /// The smallest key the grabber may shrink to (where the screen allows it).
    static let minPitchMM = 11.0
    /// The gap between neighbouring caps, as a fraction of the pitch.
    static let gapFraction: CGFloat = 0.1

    /// Lays the board out. Pure: same screen and settings, same layout.
    /// - Parameters:
    ///   - bounds: the whole screen, points.
    ///   - hinge: the hinge's dead zone (the system's division region), if the device has one.
    ///   - keyboardFraction: the board's size for this posture: its share of the height (of the
    ///     width, one-handed). nil: the posture's default. Clamped to `KeysPosture.range`.
    ///   - split: a gap down the middle (always on with a hinge).
    ///   - pointsPerMM: the screen's density, for the 19 mm cap.
    ///   - dock: the side the one-handed board docks to in portrait.
    ///   - oneHandedOnPad: an iPad in portrait uses one-handed too (else the bottom-half board).
    ///   - avoid: places the top bar must keep clear of (the camera cutout, the safe area's
    ///     rounded corners), in the same coordinates as `bounds`.
    ///   - showsClose: whether the top bar has a close button.
    static func compute(bounds: CGRect, hinge: CGRect?, device: DeviceClass, keyboardFraction: Double? = nil,
                        split: Bool = true, pointsPerMM: Double = 6, dock: KeyDock = .right,
                        oneHandedOnPad: Bool = false, avoid: [CGRect] = [], barAvoid: [CGRect]? = nil,
                        showsClose: Bool = true) -> KeyboardLayout {
        let posture = KeysPosture.of(bounds: bounds, hinge: hinge, device: device, oneHandedOnPad: oneHandedOnPad)
        let size = min(max(keyboardFraction ?? posture.defaultSize, posture.range.lowerBound), posture.range.upperBound)
        func lay(_ b: CGRect) -> KeyboardLayout {
            board(bounds: b, hinge: hinge, device: device, keyboardFraction: size, split: split,
                  pointsPerMM: pointsPerMM, dock: dock, oneHandedOnPad: oneHandedOnPad)
        }
        var out = lay(bounds)
        // Keep every key clear of the camera cutout and the safe area: if one lands on any of
        // them, lay the board out again in a smaller box (narrower, or ending above the cutout:
        // whichever keeps bigger keys), up to three times.
        var box = bounds
        for _ in 0..<3 {
            guard let hit = avoid.first(where: { r in out.keys.contains { $0.rect.insetBy(dx: -2, dy: -2).intersects(r) } }) else { break }
            var narrower = box
            if hit.midX < box.midX { narrower.size.width = box.maxX - (hit.maxX + 4); narrower.origin.x = hit.maxX + 4 }
            else { narrower.size.width = hit.minX - 4 - box.minX }
            var shorter = box
            if hit.midY > box.midY { shorter.size.height = hit.minY - 4 - box.minY }
            let a = lay(narrower), b = lay(shorter)
            let aOK = !a.keys.contains { $0.rect.intersects(hit) }, bOK = !b.keys.contains { $0.rect.intersects(hit) } && shorter != box
            switch (aOK, bOK) {
            case (true, true): (out, box) = a.pitch >= b.pitch ? (a, narrower) : (b, shorter)
            case (true, false): (out, box) = (a, narrower)
            case (false, true): (out, box) = (b, shorter)
            default: (out, box) = (a, narrower)
            }
        }
        // The top bar always spans the whole screen (it avoids cutouts by itself).
        out.topBar = CGRect(x: bounds.minX, y: bounds.minY, width: bounds.width, height: topBarHeight)
        out.posture = posture
        out.size = size
        out.body = CGRect(x: bounds.minX, y: bounds.minY + topBarHeight, width: bounds.width, height: bounds.height - topBarHeight)
        out.handle = Self.handleRect(out)
        out.bar = TopBar.lay(out.topBar, avoid: barAvoid ?? avoid, centreX: hinge.map { $0.midX } ?? bounds.midX,
                             showsClose: showsClose, hasDock: out.dock != nil)
        out.leftClick = out.bar.leftClick
        out.rightClick = out.bar.rightClick
        return out
    }

    private static func board(bounds: CGRect, hinge: CGRect?, device: DeviceClass, keyboardFraction: Double,
                              split: Bool, pointsPerMM: Double, dock: KeyDock, oneHandedOnPad: Bool) -> KeyboardLayout {
        var out = KeyboardLayout()
        out.topBar = CGRect(x: bounds.minX, y: bounds.minY, width: bounds.width, height: topBarHeight)
        let body = CGRect(x: bounds.minX, y: bounds.minY + topBarHeight, width: bounds.width, height: bounds.height - topBarHeight)
        let maxPitch = CGFloat(maxPitchMM * pointsPerMM)
        let margin: CGFloat = 8
        let rows = CGFloat(KeyTable.rows), cols = CGFloat(KeyTable.columns)

        // The click buttons sit in the top bar either side of the middle (the hinge, on a Duo).
        let centreX = hinge.map { $0.midX } ?? bounds.midX
        let clickW: CGFloat = min(96, bounds.width * 0.16)
        let clickY = bounds.minY + 8, clickH = topBarHeight - 16
        out.leftClick = CGRect(x: centreX - 6 - clickW, y: clickY, width: clickW, height: clickH)
        out.rightClick = CGRect(x: centreX + 6, y: clickY, width: clickW, height: clickH)

        if let h = hinge, h.height > h.width {
            // Duo flat, hinge top to bottom: a half on each panel, hugging the hinge.
            out.hinge = CGRect(x: h.minX, y: body.minY, width: h.width, height: body.height)
            let leftW = h.minX - body.minX - margin, rightW = body.maxX - h.maxX - margin
            let pitch = min(min(leftW, rightW) / cols, (body.height - 2 * margin) / rows, maxPitch)
            // Each panel is tall and narrow: the width sets the pitch, so the rows grow taller
            // instead (up to 1.4×, within about half the panel's height) for easier aim.
            // The grabber sets how much of the panel height the rows take (keys grow taller).
            let minRow = min(CGFloat(minPitchMM * pointsPerMM), (body.height - 2 * margin) / rows)
            let rowH = min(max(minRow, (body.height * CGFloat(keyboardFraction) - 2 * margin) / rows), (body.height - 2 * margin) / rows)
            let y0 = body.maxY - margin - rows * rowH
            out.keys = place(KeyTable.left, half: .left, x0: h.minX - 6 - cols * pitch, y0: y0, pitch: pitch, rowHeight: rowH)
                + place(KeyTable.right, half: .right, x0: h.maxX + 6, y0: y0, pitch: pitch, rowHeight: rowH)
            out.pitch = pitch
            return out
        }

        if device == .duoClosed {
            return closedDuo(out, body: body, maxPitch: maxPitch, margin: margin, size: keyboardFraction)
        }

        // A slab held upright: one-handed.
        let portrait = bounds.height > bounds.width
        if hinge == nil, portrait, device == .phone || oneHandedOnPad {
            return oneHanded(out, body: body, dock: dock, maxPitch: maxPitch, margin: margin, size: keyboardFraction)
        }

        // A slab (or a Duo with the hinge across): the board along the bottom.
        var area = body
        if let h = hinge {
            // Hinge across: the board on the bottom panel, the top panel a trackpad.
            out.hinge = CGRect(x: body.minX, y: h.minY, width: body.width, height: h.height)
            out.trackArea = CGRect(x: body.minX, y: body.minY, width: body.width, height: h.minY - body.minY)
            area = CGRect(x: body.minX, y: h.maxY, width: body.width, height: body.maxY - h.maxY)
            out.note = "Turn the Duo sideways to split the keys across the hinge."
        } else {
            // The grabber's height, but never so short the keys fall under the minimum pitch.
            let minH = min(body.height * 0.9, rows * CGFloat(minPitchMM * pointsPerMM) + 2 * margin)
            let kbH = max(body.height * CGFloat(keyboardFraction), minH)
            area = CGRect(x: body.minX, y: body.maxY - kbH, width: body.width, height: kbH)
            out.trackArea = CGRect(x: body.minX, y: body.minY, width: body.width, height: body.height - kbH)
        }
        let useSplit = split || device != .pad
        // The middle gap is one key wide when split.
        let span = cols * 2 + (useSplit ? 1 : 0)
        let pitch = min((area.width - 2 * margin) / span, (area.height - 2 * margin) / rows, maxPitch)
        let total = span * pitch
        let x0 = area.midX - total / 2
        let y0 = area.maxY - margin - rows * pitch
        out.keys = place(KeyTable.left, half: .left, x0: x0, y0: y0, pitch: pitch)
            + place(KeyTable.right, half: .right, x0: x0 + (cols + (useSplit ? 1 : 0)) * pitch, y0: y0, pitch: pitch)
        out.pitch = pitch
        if useSplit, hinge == nil {
            // The middle gap, from the board's top row down, is a trackpad strip.
            out.strip = CGRect(x: x0 + cols * pitch + pitch * 0.1, y: y0, width: pitch * 0.8, height: rows * pitch)
        }
        return out
    }

    /// The closed Duo's outer screen: one unsplit block, keys as big as the width allows. If the
    /// height can't fit five rows that big, the number row goes (to the 123 layer) and the keys
    /// grow. A thin strip along the top, under the top bar, starts the trackpad.
    private static func closedDuo(_ base: KeyboardLayout, body: CGRect, maxPitch: CGFloat, margin: CGFloat, size: Double) -> KeyboardLayout {
        var out = base
        let stripH: CGFloat = 28
        let kbH = min(body.height * CGFloat(size), body.height - stripH)
        let area = CGRect(x: body.minX, y: body.maxY - kbH, width: body.width, height: kbH)
        let cols = CGFloat(KeyTable.columns) * 2
        let byWidth = min((area.width - 2 * margin) / cols, maxPitch)
        let full = min(byWidth, (area.height - margin) / CGFloat(KeyTable.rows))
        let compactPitch = min(byWidth, (area.height - margin) / CGFloat(KeyTable.rows - 1))
        let compact = compactPitch > full + 0.5
        let (lt, rt) = compact ? (KeyTable.compactLeft, KeyTable.compactRight) : (KeyTable.left, KeyTable.closedRight)
        let pitch = compact ? compactPitch : full
        let rows = CGFloat(lt.count)
        let x0 = area.midX - cols * pitch / 2
        let y0 = area.maxY - margin - rows * pitch
        out.keys = place(lt, half: .left, x0: x0, y0: y0, pitch: pitch)
            + place(rt, half: .right, x0: x0 + CGFloat(KeyTable.columns) * pitch, y0: y0, pitch: pitch)
        out.pitch = pitch
        out.compact = compact
        out.trackArea = CGRect(x: body.minX, y: body.minY, width: body.width, height: max(stripH, y0 - body.minY - 2))
        return out
    }

    /// Taller keys in one-handed mode: rows are this much taller than the pitch across.
    static let oneHandedRowScale: CGFloat = 1.25
    /// The board's share of the width in one-handed mode.
    static let oneHandedWidth: CGFloat = 0.75

    /// Portrait, one-handed: the whole board (no split) in 75% of the width against `dock`,
    /// keys taller than wide; the rest of that side is the trackpad.
    private static func oneHanded(_ base: KeyboardLayout, body: CGRect, dock: KeyDock, maxPitch: CGFloat, margin: CGFloat,
                                  size: Double) -> KeyboardLayout {
        var out = base
        out.dock = dock
        let cols = CGFloat(KeyTable.columns) * 2, rows = CGFloat(KeyTable.rows)
        let boardW = body.width * CGFloat(size)
        let pitch = min((boardW - margin) / cols, (body.height * 0.7) / (rows * oneHandedRowScale), maxPitch)
        let rowH = pitch * oneHandedRowScale
        let x0 = dock == .left ? body.minX + margin / 2 : body.maxX - margin / 2 - cols * pitch
        let y0 = body.maxY - margin - rows * rowH
        let left = place(KeyTable.left, half: .left, x0: x0, y0: y0, pitch: pitch, rowHeight: rowH)
        let right = place(KeyTable.right, half: .right, x0: x0 + CGFloat(KeyTable.columns) * pitch, y0: y0, pitch: pitch, rowHeight: rowH)
        out.keys = left + right
        out.pitch = pitch
        // The other side, top to bottom, is the trackpad.
        let trackW = body.width - cols * pitch - margin
        out.trackArea = dock == .left
            ? CGRect(x: body.maxX - trackW, y: body.minY, width: trackW, height: body.height)
            : CGRect(x: body.minX, y: body.minY, width: trackW, height: body.height)
        return out
    }

    /// Frames for one half's rows, top row first, with the cap gap taken out.
    private static func place(_ table: [[KeySlot]], half: KeyHalf, x0: CGFloat, y0: CGFloat, pitch: CGFloat,
                              rowHeight: CGFloat? = nil) -> [KeyFrame] {
        let g = pitch * gapFraction
        let rh = rowHeight ?? pitch
        return table.enumerated().flatMap { r, row in
            row.map { s in
                let full = CGRect(x: x0 + CGFloat(s.col) * pitch + g / 2, y: y0 + CGFloat(r) * rh + g / 2,
                                  width: CGFloat(s.width) * pitch - g, height: rh - g)
                // A stacked half key: the top or bottom half of the slot, with a small gap between.
                let rect: CGRect
                switch s.part {
                case 1, 2: rect = CGRect(x: full.minX, y: s.part == 1 ? full.minY : full.midY + g / 4,
                                         width: full.width, height: full.height / 2 - g / 4)
                case 3, 4: rect = CGRect(x: s.part == 3 ? full.minX : full.midX + g / 4, y: full.minY,
                                         width: full.width / 2 - g / 4, height: full.height)
                default: rect = full
                }
                return KeyFrame(key: s.key, rect: rect, half: half)
            }
        }
    }

    /// What is under `p`.
    func zone(at p: CGPoint) -> TouchZone {
        if leftClick.contains(p) { return .leftClick }
        if rightClick.contains(p) { return .rightClick }
        if topBar.contains(p) { return .topBar }
        if let k = keys.first(where: { $0.rect.contains(p) }) { return .key(k.key) }
        if let h = hinge, h.insetBy(dx: -6, dy: 0).contains(p) { return .hinge }
        if let s = strip, s.contains(p) { return .strip }
        if let t = trackArea, t.contains(p) { return .trackArea }
        // Within a gap's width of a key: that key, for a tap that just missed.
        let reach = pitch * Self.gapFraction * 1.5
        let near = keys.first { $0.rect.insetBy(dx: -reach, dy: -reach).contains(p) }
        return .gap(nearest: near?.key)
    }

    /// The board's bounding box (for drawing the base under the keys).
    func boardRect(_ half: KeyHalf) -> CGRect {
        keys.filter { $0.half == half }.map(\.rect).reduce(CGRect.null) { $0.union($1) }
    }
}


/// The top bar's controls, laid out left to right with nothing overlapping and nothing in a
/// cutout: [close] [Keyboard|Trackpad] … [L-click] [R-click] … [dock] [● status] [gear].
/// Labels shrink to icons when space is tight; the status text gets whatever room is left.
struct TopBar: Equatable {
    var close: CGRect?
    var mode: CGRect = .zero
    var modeWide = true
    var leftClick: CGRect = .zero
    var rightClick: CGRect = .zero
    var clicksWide = true
    var dock: CGRect?
    var dot: CGRect = .zero
    /// The status text; zero width when there's no room for it.
    var status: CGRect = .zero
    var gear: CGRect = .zero

    /// Every control, for overlap checks.
    var all: [CGRect] { [close, mode, leftClick, rightClick, dock, dot, gear].compactMap { $0 } + (status.width > 0 ? [status] : []) }

    static let pad: CGFloat = 12, gap: CGFloat = 8, button: CGFloat = 40

    /// Pure. `avoid` pushes the controls in from either end (a cutout near the left pushes the
    /// left group right; near the right, the right group left).
    static func lay(_ bar: CGRect, avoid: [CGRect], centreX: CGFloat, showsClose: Bool, hasDock: Bool) -> TopBar {
        var t = TopBar()
        let h = bar.height - 2 * gap, y = bar.minY + gap
        // The usable span: past anything to avoid that overlaps the bar.
        var lo = bar.minX + pad, hi = bar.maxX - pad
        for a in avoid where a.intersects(bar) {
            if a.midX < bar.midX { lo = max(lo, a.maxX + gap) } else { hi = min(hi, a.minX - gap) }
        }
        func rect(_ x: CGFloat, _ w: CGFloat) -> CGRect { CGRect(x: x, y: y, width: w, height: h) }

        // Right end, from the right: gear, then the dock toggle.
        var right = hi
        t.gear = rect(right - button, button); right = t.gear.minX - gap
        if hasDock { let d = rect(right - button, button); t.dock = d; right = d.minX - gap }

        // Left end: close, then the mode switch.
        var left = lo
        if showsClose { let c = rect(left, button); t.close = c; left = c.maxX + gap }

        // Widest first; shrink until everything fits.
        let dotW: CGFloat = 20, minStatus: CGFloat = 0
        for (modeW, clickW) in [(190.0, 96.0), (92.0, 96.0), (92.0, 64.0), (84.0, 52.0)] as [(CGFloat, CGFloat)] {
            let modeR = rect(left, modeW)
            let pair = 2 * clickW + gap
            // Centre the clicks on the middle (the hinge), but keep them between the mode
            // switch and the dot.
            var x = centreX - pair / 2
            x = max(x, modeR.maxX + gap)
            x = min(x, right - dotW - gap - pair)
            guard x >= modeR.maxX + gap - 0.5 else { continue }
            t.mode = modeR; t.modeWide = modeW > 100
            t.leftClick = rect(x, clickW); t.rightClick = rect(x + clickW + gap, clickW); t.clicksWide = clickW > 80
            t.dot = rect(t.rightClick.maxX + gap, dotW)
            let statusW = right - t.dot.maxX
            t.status = statusW > 60 + minStatus ? rect(t.dot.maxX, statusW) : rect(t.dot.maxX, 0)
            return t
        }
        // Too narrow for everything: the dock toggle goes (it's in settings too), icons only,
        // clicks squeezed into what's left.
        if t.dock != nil { t.dock = nil; right = t.gear.minX - gap }
        t.mode = rect(left, 72); t.modeWide = false
        let clickW = max(20, (right - dotW - t.mode.maxX - 3 * gap) / 2)
        t.leftClick = rect(t.mode.maxX + gap, clickW); t.rightClick = rect(t.leftClick.maxX + gap, clickW); t.clicksWide = false
        t.dot = rect(t.rightClick.maxX + gap, dotW); t.status = rect(t.dot.maxX, 0)
        return t
    }
}


/// How the screen is being used: each keeps its own keyboard size (the grabber and the Key
/// size slider), saved separately.
enum KeysPosture: String, CaseIterable {
    /// A phone held sideways (or a Duo with the hinge across): the board along the bottom.
    case slab
    /// A phone held upright: the board docked to one side, its *width* adjustable.
    case oneHanded
    /// The Duo opened flat, a half on each panel.
    case duoOpen
    /// The Duo folded shut: its outer screen.
    case duoClosed
    /// An iPad.
    case pad

    /// Pure: which posture a screen is in (the same decisions `compute` makes).
    static func of(bounds: CGRect, hinge: CGRect?, device: DeviceClass, oneHandedOnPad: Bool) -> KeysPosture {
        if let h = hinge, h.height > h.width { return .duoOpen }
        if device == .duoClosed { return .duoClosed }
        if hinge == nil, bounds.height > bounds.width, device == .phone || oneHandedOnPad { return .oneHanded }
        return device == .pad ? .pad : .slab
    }

    /// The share of the space the board takes: of the height, or of the width when one-handed.
    var range: ClosedRange<Double> {
        switch self {
        case .slab, .pad: 0.35...0.9
        case .oneHanded: 0.6...0.95
        case .duoOpen: 0.35...0.95
        case .duoClosed: 0.6...0.97
        }
    }
    var defaultSize: Double {
        switch self {
        case .slab: 0.75
        case .pad: 0.5
        case .oneHanded: 0.75
        case .duoOpen: 0.55
        case .duoClosed: 0.92
        }
    }
    /// The grabber drags sideways in one-handed mode, up and down otherwise.
    var resizesWidth: Bool { self == .oneHanded }

    /// Gentle snap points: a drag that ends within 2.5% of one lands on it.
    static let presets: [Double] = [0.5, 0.6, 0.67, 0.75, 0.85]
    func snapped(_ v: Double) -> Double {
        let c = min(max(v, range.lowerBound), range.upperBound)
        if let p = Self.presets.first(where: { abs($0 - c) < 0.025 && range.contains($0) }) { return p }
        return c
    }

    /// Where each posture's size is saved.
    var storageKey: String { "duoKeys.size.\(rawValue)" }
    func load(_ d: UserDefaults = .standard) -> Double {
        d.object(forKey: storageKey) == nil ? defaultSize : min(max(d.double(forKey: storageKey), range.lowerBound), range.upperBound)
    }
    func save(_ v: Double, _ d: UserDefaults = .standard) { d.set(min(max(v, range.lowerBound), range.upperBound), forKey: storageKey) }
}
