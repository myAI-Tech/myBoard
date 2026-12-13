// TouchSurface.swift: a clear view over the whole screen that hands every finger to the core.
//
// SwiftUI's gestures can't follow many fingers at once, so this is a small UIKit view. Each
// touch gets a number for its whole life; every sample the screen took (120 Hz on some
// phones) goes to the core, not just the latest, for smooth and accurate pointer motion.

import SwiftUI
import UIKit

struct TouchSurface: UIViewRepresentable {
    let model: KeyboardModel

    func makeUIView(context: Context) -> SurfaceView {
        let v = SurfaceView()
        v.model = model
        v.isMultipleTouchEnabled = true
        v.backgroundColor = .clear
        return v
    }

    func updateUIView(_ v: SurfaceView, context: Context) {
        v.model = model
    }

    final class SurfaceView: UIView {
        weak var model: KeyboardModel?
        /// Each live touch's number.
        private var ids: [ObjectIdentifier: UInt32] = [:]
        private var nextID: UInt32 = 0

        private func feed(_ touches: Set<UITouch>, _ phase: TouchPhase, _ event: UIEvent?) {
            guard let model else { return }
            for t in touches {
                let key = ObjectIdentifier(t)
                if phase == .began {
                    nextID &+= 1
                    ids[key] = nextID
                }
                guard let id = ids[key] else { continue }
                let samples = phase == .moved ? (event?.coalescedTouches(for: t) ?? [t]) : [t]
                for s in samples {
                    model.touch(id: id, phase: phase, at: s.location(in: self), time: s.timestamp)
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
