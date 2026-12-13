// KeyboardModel.swift: the app's state. Holds the core's `Keyboard` and the `Connection`, and
// passes what one says to the other.
//
// Touch -> Keyboard (core) -> events -> Connection -> Link (core) -> socket.
//
// The screen redraws only when the core says the picture changed (a key went down, a layer
// switched), never on a finger moving the pointer: that kept the pointer smooth in the
// prototype.

import Observation
import QuartzCore
import UIKit

@Observable
final class KeyboardModel {
    /// What to draw. Replaced only when the core says it changed.
    private(set) var picture: Picture
    let look: Look
    let connection = Connection()
    /// On the open Duo: use the back screen as the trackpad (the duo-thumbs board).
    var rearTrackpad = false

    @ObservationIgnored let keyboard: Keyboard
    @ObservationIgnored private var frameTimer: CADisplayLink?
    @ObservationIgnored private let haptic = UIImpactFeedbackGenerator(style: .light)

    init() {
        keyboard = Keyboard(posture: .slab)
        look = keyboard.look()
        picture = keyboard.picture()
    }

    func start() {
        connection.start()
        haptic.prepare()
        guard frameTimer == nil else { return }
        let timer = CADisplayLink(target: self, selector: #selector(frame(_:)))
        timer.add(to: .main, forMode: .common)
        frameTimer = timer
    }

    func stop() {
        frameTimer?.invalidate()
        frameTimer = nil
    }

    /// The screen or posture changed: lay out again.
    func update(screen: ScreenInfo, posture: Posture) {
        keyboard.setPosture(posture: posture)
        keyboard.setScreen(screen: screen)
        picture = keyboard.picture()
    }

    // MARK: Input

    func touch(id: UInt32, phase: TouchPhase, at p: CGPoint, time: TimeInterval) {
        act(keyboard.touch(id: id, phase: phase, x: p.x, y: p.y, time: time))
    }

    func chooseTrackpad(_ on: Bool) {
        act(keyboard.chooseTrackpad(on: on))
    }

    /// Once per display frame: key repeat, the trackpad's idle revert.
    @objc private func frame(_ link: CADisplayLink) {
        act(keyboard.tick(time: link.timestamp))
    }

    /// Does what the core said: send events, tick, redraw.
    private func act(_ r: Reaction) {
        r.send.forEach(connection.send)
        if r.haptic { haptic.impactOccurred(intensity: 0.6) }
        if r.redraw { picture = keyboard.picture() }
    }
}
