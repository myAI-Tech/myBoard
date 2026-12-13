// InputModes.swift: turning touches into key presses and pointer moves. A pure reducer.
//
// `KeysInput.reduce(state, event)` returns the new state and what to send to the Mac. The
// touch surface feeds it touches (with the zone each one started in, from `KeyboardLayout`)
// and a tick every frame; nothing here touches the screen or the network.
//
// Keyboard mode: a finger down on a key sends key-down, lifting it sends key-up. Any number of
// keys at once (rollover); modifiers stay held while pressed; a double tap on Shift locks caps;
// a held key repeats; Sym switches some letters to punctuation.
//
// Trackpad: a finger that starts off the keys (a gap, the hinge strip, the trackpad area, a
// click button) and travels more than 6 pt flips the whole surface into trackpad mode. Then key
// taps are ignored: one finger moves the pointer (faster moves go further), a tap clicks, a
// two-finger tap right-clicks, two fingers scroll, and holding L-click while moving drags.
// After the idle delay with no finger down it flips back to keys, unless Trackpad was chosen by
// hand.
//
// Layer: Core. Map: Docs/ENGINE.md. Style: Docs/SWIFT_FOR_FP.md.
// Key types: KeysMode, TouchPhase, KeysEvent, KeysOutput, KeysInput.

import CoreGraphics
import Foundation

enum KeysMode: String, Equatable, CaseIterable { case keyboard, trackpad }

enum TouchPhase: Equatable { case began, moved, ended, cancelled }

/// What the reducer is told.
enum KeysEvent: Equatable {
    /// A touch: its id, phase, position, time, and the zone it started in (only read at `began`).
    case touch(id: Int, phase: TouchPhase, at: CGPoint, time: Double, zone: TouchZone)
    /// Once a frame: idle revert and key repeat.
    case tick(Double)
    /// The Keyboard / Trackpad buttons.
    case chooseMode(KeysMode)
}

/// What the shell does as a result.
enum KeysOutput: Equatable {
    case send(InputEvent)
    /// A small haptic tick (a key went down).
    case tick
}

struct KeysInput: Equatable {
    struct Tuning: Equatable {
        /// Travel that turns a touch off the keys into a trackpad drag, points.
        var dragThreshold: CGFloat = 6
        /// Seconds with no finger down before auto-trackpad goes back to keys (0.2…3).
        var idleDelay: Double = 0.8
        var repeatDelay = 0.45
        var repeatInterval = 0.05
        /// A tap: shorter than this and moved less than the drag threshold.
        var tapTime = 0.25
        var doubleTapTime = 0.35
        /// Pointer speed: points on the Mac per point of finger travel, moving slowly (0.5…4).
        var pointerGain: CGFloat = 1.6
        /// How much faster quick flicks go (0: none, 1: normal, 2: a lot). A smooth curve on the
        /// finger's speed, like the Mac's own trackpad.
        var acceleration: CGFloat = 1
        /// The finger speed (points per second) halfway up the curve.
        var accelerationKnee: CGFloat = 700
    }

    /// What each finger down is doing.
    enum Finger: Equatable {
        /// Holding a key (the key actually sent, after Sym).
        case key(KeyID, sent: KeyID, downAt: Double, lastRepeat: Double)
        /// Off the keys, not moved far enough yet to decide.
        case pending(start: CGPoint, zone: TouchZone, time: Double)
        /// Moving the pointer (or a scroll finger).
        case pointer(last: CGPoint, start: CGPoint, time: Double, moved: Bool)
        /// Holding a click button down (drag-select when it moves).
        case clickButton(MouseButton, last: CGPoint)
        /// Ignored until it lifts (a key tap while in trackpad mode).
        case ignored
    }

    var tuning = Tuning()
    /// Trackpad chosen by hand: stays until Keyboard is chosen.
    var manualTrackpad = false
    /// Flipped to trackpad by a drag; reverts after the idle delay.
    var autoTrackpad = false
    var fingers: [Int: Finger] = [:]
    var capsLock = false
    var symLayer = false
    /// The 123 layer (compact board).
    var numLayer = false
    /// When Shift last went up after a quick tap (for the double tap that locks caps).
    var lastShiftTap: Double?
    /// Where each key finger first touched and last was (to spot a two-finger drag on keys).
    var keyStarts: [Int: CGPoint] = [:]
    var keyLast: [Int: CGPoint] = [:]
    /// The time since the previous pointer sample (for the finger's speed), and when it was.
    var sampleGap: Double = 1.0 / 60
    var lastSampleTime: Double?
    /// When the last finger left the trackpad.
    var lastPointerTime = 0.0
    /// Most fingers on the trackpad during the current gesture (two-finger tap = right click).
    var gestureFingers = 0

    var mode: KeysMode { manualTrackpad || autoTrackpad ? .trackpad : .keyboard }

    /// Modifiers held right now (keys down, plus caps lock as shift).
    var modifiers: Modifiers {
        var m = Modifiers()
        for case .key(let k, _, _, _) in fingers.values { if let mod = k.modifier { m.insert(mod) } }
        if capsLock { m.insert(.shift) }
        return m
    }

    /// Fingers whose key the Sym layer shifted (e.g. ? is Shift + /).
    var symShifted: Set<Int> = []
    /// The modifiers to send for finger `id`'s key.
    func mods(_ id: Int) -> Modifiers { symShifted.contains(id) ? modifiers.union(.shift) : modifiers }

    /// Keys held, for drawing them pressed.
    var pressed: Set<KeyID> { Set(fingers.values.compactMap { if case .key(let k, _, _, _) = $0 { k } else { nil } }) }

    static func reduce(_ state: KeysInput, _ event: KeysEvent) -> (KeysInput, [KeysOutput]) {
        var s = state
        var out: [KeysOutput] = []
        switch event {
        case .chooseMode(let m):
            s.manualTrackpad = m == .trackpad
            s.autoTrackpad = false
            s.lastPointerTime = 0

        case .tick(let t):
            // Repeat held keys.
            for (id, f) in s.fingers {
                guard case .key(let k, let sent, let down, let last) = f, !k.isModifier, k != .sym, k != .num,
                      t - down >= s.tuning.repeatDelay, t - last >= s.tuning.repeatInterval,
                      let u = sent.hidUsage else { continue }
                s.fingers[id] = .key(k, sent: sent, downAt: down, lastRepeat: t)
                out.append(.send(.keyDown(usage: u, mods: s.mods(id))))
            }
            // Idle: auto-trackpad goes back to keys.
            if s.autoTrackpad, !s.hasPointerFingers, t - s.lastPointerTime >= s.tuning.idleDelay {
                s.autoTrackpad = false
            }

        case .touch(let id, let phase, let p, let t, let zone):
            switch phase {
            case .began: out += s.begin(id, at: p, time: t, zone: zone)
            case .moved: out += s.move(id, to: p, time: t)
            case .ended: out += s.end(id, at: p, time: t, cancelled: false)
            case .cancelled: out += s.end(id, at: p, time: t, cancelled: true)
            }
        }
        return (s, out)
    }

    private var hasPointerFingers: Bool {
        fingers.values.contains { if case .pointer = $0 { true } else if case .clickButton = $0 { true } else { false } }
    }

    private var pointerCount: Int { fingers.values.filter { if case .pointer = $0 { true } else { false } }.count }

    // The three touch phases mutate a local copy (`s` in `reduce`), so they are `mutating`.

    private mutating func begin(_ id: Int, at p: CGPoint, time t: Double, zone: TouchZone) -> [KeysOutput] {
        switch zone {
        case .leftClick, .rightClick:
            let b: MouseButton = zone == .leftClick ? .left : .right
            fingers[id] = .clickButton(b, last: p)
            return [.send(.button(b, down: true)), .tick]
        case .topBar:
            fingers[id] = .ignored
            return []
        default: break
        }
        if mode == .trackpad {
            // On the trackpad every finger is a pointer finger, keys or not.
            if pointerCount == 0 { gestureFingers = 0 }
            fingers[id] = .pointer(last: p, start: p, time: t, moved: false)
            gestureFingers = max(gestureFingers, pointerCount)
            return []
        }
        if case .key(let k) = zone {
            keyStarts[id] = p
            keyLast[id] = p
            if k == .sym || k == .num {
                if k == .sym { symLayer.toggle() } else { numLayer.toggle() }
                fingers[id] = .key(k, sent: k, downAt: t, lastRepeat: t)
                return [.tick]
            }
            let sent = layered(k)
            fingers[id] = .key(k, sent: sent, downAt: t, lastRepeat: t)
            if symLayer && !numLayer && k.symbol != nil && k.symbolShift { symShifted.insert(id) } else { symShifted.remove(id) }
            guard let u = sent.hidUsage else { return [] }
            return [.send(.keyDown(usage: u, mods: mods(id))), .tick]
        }
        fingers[id] = .pending(start: p, zone: zone, time: t)
        return []
    }

    private mutating func move(_ id: Int, to p: CGPoint, time t: Double) -> [KeysOutput] {
        guard let f = fingers[id] else { return [] }
        switch f {
        case .pending(let start, _, _):
            guard hypot(p.x - start.x, p.y - start.y) > tuning.dragThreshold else { return [] }
            // Off the keys and moving: the whole surface becomes a trackpad.
            autoTrackpad = true
            if pointerCount == 0 { gestureFingers = 0 }
            fingers[id] = .pointer(last: p, start: start, time: t, moved: true)
            gestureFingers = max(gestureFingers, pointerCount)
            return [.send(pointerMove(dx: p.x - start.x, dy: p.y - start.y))]
        case .pointer(let last, let start, let t0, let moved):
            let dx = p.x - last.x, dy = p.y - last.y
            sampleGap = t - (lastSampleTime ?? t - 1.0 / 60)
            lastSampleTime = t
            let nowMoved = moved || hypot(p.x - start.x, p.y - start.y) > tuning.dragThreshold
            fingers[id] = .pointer(last: p, start: start, time: t0, moved: nowMoved)
            lastPointerTime = t
            if pointerCount >= 2 {
                // Two fingers scroll; each finger carries half the motion.
                return nowMoved ? [.send(.scroll(dx: Float(dx / 2), dy: Float(dy / 2)))] : []
            }
            return nowMoved ? [.send(pointerMove(dx: dx, dy: dy))] : []
        case .clickButton(let b, let last):
            // Holding a click button and moving: drag (select, move windows).
            fingers[id] = .clickButton(b, last: p)
            sampleGap = t - (lastSampleTime ?? t - 1.0 / 60)
            lastSampleTime = t
            lastPointerTime = t
            if !manualTrackpad { autoTrackpad = true }
            return [.send(pointerMove(dx: p.x - last.x, dy: p.y - last.y))]
        case .key(let k, let sent, _, _):
            keyLast[id] = p
            // Two fingers dragging together, even on keys, start the trackpad: lift their keys and
            // turn both into pointer fingers.
            guard let start = keyStarts[id], hypot(p.x - start.x, p.y - start.y) > tuning.dragThreshold * 2 else { return [] }
            let others = fingers.filter { oid, f in
                if oid == id { return false }
                if case .key = f, let s = keyStarts[oid], let q = keyLast[oid] { return hypot(q.x - s.x, q.y - s.y) > tuning.dragThreshold } else { return false }
            }
            guard let (oid, of) = others.first, case .key(let ok, let osent, _, _) = of else { return [] }
            var out: [KeysOutput] = []
            for (kk, ss) in [(k, sent), (ok, osent)] where kk != .sym && kk != .num {
                if let u = ss.hidUsage { out.append(.send(.keyUp(usage: u, mods: []))) }
            }
            fingers[id] = .pointer(last: p, start: start, time: t, moved: true)
            fingers[oid] = .pointer(last: keyLast[oid] ?? p, start: keyStarts[oid] ?? p, time: t, moved: true)
            autoTrackpad = true
            gestureFingers = 2
            lastPointerTime = t
            return out
        case .ignored:
            return []
        }
    }

    /// The key actually typed through the 123 and Sym layers.
    private func layered(_ k: KeyID) -> KeyID {
        if numLayer, let n = k.number { return n }
        if symLayer, let s = k.symbol { return s }
        return k
    }

    private mutating func end(_ id: Int, at p: CGPoint, time t: Double, cancelled: Bool) -> [KeysOutput] {
        keyStarts[id] = nil
        keyLast[id] = nil
        guard let f = fingers.removeValue(forKey: id) else { return [] }
        switch f {
        case .key(let k, let sent, let down, _):
            if k == .sym || k == .num { return [] }
            var out: [KeysOutput] = []
            if let u = sent.hidUsage { out.append(.send(.keyUp(usage: u, mods: mods(id)))) }
            symShifted.remove(id)
            if k == .shift, t - down < tuning.tapTime {
                // A quick tap; two in a row lock (or unlock) caps.
                if let last = lastShiftTap, t - last < tuning.doubleTapTime {
                    capsLock.toggle()
                    lastShiftTap = nil
                } else {
                    lastShiftTap = t
                }
            }
            return out
        case .pending(_, let zone, _):
            // A tap that just missed a key types it.
            guard !cancelled, case .gap(let near?) = zone, mode == .keyboard else { return [] }
            let sent = layered(near)
            guard let u = sent.hidUsage else { return [] }
            let m = symLayer && !numLayer && near.symbol != nil && near.symbolShift ? modifiers.union(.shift) : modifiers
            return [.send(.keyDown(usage: u, mods: m)), .send(.keyUp(usage: u, mods: m)), .tick]
        case .pointer(_, _, let t0, let moved):
            lastPointerTime = t
            guard !cancelled, !moved, t - t0 < tuning.tapTime else { return [] }
            // A tap on the trackpad clicks. The last finger of a two-finger tap right-clicks.
            if pointerCount > 0 { return [] }
            let b: MouseButton = gestureFingers >= 2 ? .right : .left
            gestureFingers = 0
            return [.send(.button(b, down: true)), .send(.button(b, down: false))]
        case .clickButton(let b, _):
            lastPointerTime = t
            return [.send(.button(b, down: false))]
        case .ignored:
            return []
        }
    }

    /// Pointer motion with acceleration: quick flicks go further than slow nudges.
    private func pointerMove(dx: CGFloat, dy: CGFloat) -> InputEvent {
        Self.pointerMove(dx: dx, dy: dy, dt: sampleGap, tuning: tuning)
    }

    /// Pure: the pointer motion for a finger movement of (dx, dy) over `dt` seconds. The gain
    /// rises smoothly from `pointerGain` (slow) to `pointerGain × (1 + 2.5 × acceleration)`
    /// (fast), half-way at `accelerationKnee` points per second.
    static func pointerMove(dx: CGFloat, dy: CGFloat, dt: Double, tuning: Tuning) -> InputEvent {
        let gap = CGFloat(min(max(dt, 1.0 / 480), 1.0 / 30))
        let speed = hypot(dx, dy) / gap
        let s2 = speed * speed, knee2 = tuning.accelerationKnee * tuning.accelerationKnee
        let k = tuning.pointerGain * (1 + 2.5 * tuning.acceleration * s2 / (s2 + knee2))
        return .move(dx: Float(dx * k), dy: Float(dy * k))
    }
}
