// Arrange.swift: moving, resizing, splitting and joining the board, and turning on trackpad
// areas in the free glass round it.
//
// The core does the arranging (`arrange.rs`): this file only turns gestures into an
// `Arrangement` and saves it. One arrangement per posture (phone sideways, Duo open, ...),
// kept in UserDefaults. It holds five numbers about the board's shape and nothing typed
// (docs/PRIVACY.md, row 6).

import SwiftUI

/// Saved arrangements, one per posture.
enum Arrangements {
    /// Every posture, to load them all at launch.
    static let postures: [Posture] = [.slab, .oneHanded, .duoOpen, .duoClosed, .duoThumbs, .pad]

    /// What goes on disk: the `Arrangement` record, as JSON.
    private struct Saved: Codable {
        var scale, dx, dy: Double
        var gap: Double?
        var trackpad: Bool?
    }

    private static func key(_ p: Posture) -> String { "arrangement.\(p)" }

    static func load(_ p: Posture) -> Arrangement? {
        guard let data = UserDefaults.standard.data(forKey: key(p)),
              let s = try? JSONDecoder().decode(Saved.self, from: data) else { return nil }
        return Arrangement(scale: s.scale, dx: s.dx, dy: s.dy, gap: s.gap, trackpad: s.trackpad)
    }

    /// `nil` forgets it: the board goes back to how its file has it.
    static func save(_ a: Arrangement?, for p: Posture) {
        guard let a else { return UserDefaults.standard.removeObject(forKey: key(p)) }
        let s = Saved(scale: a.scale, dx: a.dx, dy: a.dy, gap: a.gap, trackpad: a.trackpad)
        UserDefaults.standard.set(try? JSONEncoder().encode(s), forKey: key(p))
    }
}

extension Arrangement {
    /// As the board file has it.
    static let asDesigned = Arrangement(scale: 1, dx: 0, dy: 0, gap: nil, trackpad: nil)
}

/// Laid over the board while arranging, instead of the touch surface: one finger drags the
/// board, two fingers pinch it bigger or smaller. Nothing is typed meanwhile.
struct ArrangeSurface: View {
    let model: KeyboardModel
    /// The arrangement and the board's centre when the gesture began.
    @State private var start: (Arrangement, CGPoint)?

    var body: some View {
        Color.clear
            .contentShape(Rectangle())
            .gesture(SimultaneousGesture(DragGesture(minimumDistance: 0), MagnifyGesture()).onChanged { g in
                let (a, _) = begin()
                var next = a
                if let drag = g.first { next.dx = a.dx + drag.translation.width; next.dy = a.dy + drag.translation.height }
                if let pinch = g.second { next.scale = min(1, max(0.5, a.scale * pinch.magnification)) }
                model.arrange(next)
            }.onEnded { _ in settle() })
            .overlay {
                // The board's outline and a hint, so it's clear the keys are being arranged.
                RoundedRectangle(cornerRadius: model.picture.pitch * 0.25)
                    .strokeBorder(Color(model.look.accent), style: StrokeStyle(lineWidth: 1.5, dash: [6, 4]))
                    .frame(width: model.picture.board.width + 16, height: model.picture.board.height + 16)
                    .position(x: model.picture.board.rect.midX, y: model.picture.board.rect.midY)
                    .allowsHitTesting(false)
            }
    }

    private func begin() -> (Arrangement, CGPoint) {
        if let start { return start }
        let s = (model.arrangement, CGPoint(x: model.picture.board.rect.midX, y: model.picture.board.rect.midY))
        start = s
        return s
    }

    /// The core keeps the board on screen, so a drag past the edge stops there. Save where
    /// the board really went, so dragging back moves it straight away.
    private func settle() {
        guard let (a, centre) = start else { return }
        start = nil
        var done = model.arrangement
        done.dx = a.dx + model.picture.board.rect.midX - centre.x
        done.dy = a.dy + model.picture.board.rect.midY - centre.y
        model.arrange(done)
    }
}

/// The top bar while arranging: split or join, trackpad areas, reset and done.
struct ArrangeBar: View {
    let model: KeyboardModel

    var body: some View {
        let pic = model.picture
        HStack(spacing: 18) {
            Text("Drag to move, pinch to resize").foregroundStyle(.secondary)
            Spacer()
            // A board in one block has no halves to split.
            if let gap = pic.gap {
                Button(gap > 0.25 ? "Join" : "Split") { model.arrange(with: { $0.gap = gap > 0.25 ? 0 : 1 }) }
            }
            Toggle("Trackpad areas", isOn: Binding(
                get: { model.arrangement.trackpad ?? !model.picture.trackpad.isEmpty },
                set: { on in model.arrange(with: { $0.trackpad = on }) }))
                .fixedSize()
            Button("Reset") { model.resetArrangement() }
            Button("Done") { model.arranging = false }.bold()
        }
    }
}
