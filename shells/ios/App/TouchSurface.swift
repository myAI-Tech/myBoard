// TouchSurface.swift: a clear view that hands every finger to the core: the front keyboard,
// or a back trackpad (the outer screen, or the practice pad).
//
// SwiftUI's gestures can't follow many fingers at once, so this is a small UIKit view. Each
// touch gets a number for its whole life; every sample the screen took (120 Hz on some
// phones) goes to the core, not just the latest, for smooth and accurate pointer motion.

import SwiftUI
import UIKit

struct TouchSurface: UIViewRepresentable {
    /// Where each touch sample goes: (touch number, phase, position, time).
    typealias Feed = (UInt32, TouchPhase, CGPoint, TimeInterval) -> Void
    let feed: Feed

    /// The front keyboard.
    init(model: KeyboardModel) {
        feed = { model.touch(id: $0, phase: $1, at: $2, time: $3) }
    }

    /// A back trackpad.
    init(rear model: KeyboardModel) {
        feed = { model.rearTouch(id: $0, phase: $1, at: $2, time: $3) }
    }

    func makeUIView(context: Context) -> SurfaceView {
        let v = SurfaceView()
        v.onTouch = feed
        v.isMultipleTouchEnabled = true
        v.backgroundColor = .clear
        return v
    }

    func updateUIView(_ v: SurfaceView, context: Context) {
        v.onTouch = feed
    }

    final class SurfaceView: UIView {
        var onTouch: Feed?
        /// Each live touch's number.
        private var ids: [ObjectIdentifier: UInt32] = [:]
        private var nextID: UInt32 = 0

        private func feed(_ touches: Set<UITouch>, _ phase: TouchPhase, _ event: UIEvent?) {
            guard let onTouch else { return }
            for t in touches {
                let key = ObjectIdentifier(t)
                if phase == .began {
                    nextID &+= 1
                    ids[key] = nextID
                }
                guard let id = ids[key] else { continue }
                let samples = phase == .moved ? (event?.coalescedTouches(for: t) ?? [t]) : [t]
                for s in samples {
                    onTouch(id, phase, s.location(in: self), s.timestamp)
                }
                if phase == .ended || phase == .cancelled { ids[key] = nil }
            }
        }

        override func touchesBegan(_ t: Set<UITouch>, with e: UIEvent?) { feed(t, .began, e) }
        override func touchesMoved(_ t: Set<UITouch>, with e: UIEvent?) { feed(t, .moved, e) }
        override func touchesEnded(_ t: Set<UITouch>, with e: UIEvent?) { feed(t, .ended, e) }
        override func touchesCancelled(_ t: Set<UITouch>, with e: UIEvent?) { feed(t, .cancelled, e) }
    }
}
