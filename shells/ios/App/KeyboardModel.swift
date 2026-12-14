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
    /// The one model: the keyboard screen and the outer (back) screen share it.
    static let shared = KeyboardModel()

    /// What to draw. Replaced only when the core says it changed.
    private(set) var picture: Picture
    let look: Look
    let connection = Connection()
    /// Where back-trackpad touches come from, if anywhere.
    enum BackPad: Equatable {
        case off
        /// A practice pad on the front screen (not mirrored).
        case practice
        /// The real outer screen, which iOS gave us as a scene with this role.
        case outerScreen(String)
    }
    private(set) var backPad: BackPad = .off
    /// Fingers counting on the back trackpad right now (for the hint).
    private(set) var backFingers: UInt32 = 0
    /// The outer screen is the trackpad, so the front shows the all-keys duo-thumbs board.
    var rearTrackpad: Bool { if case .outerScreen = backPad { true } else { false } }

    @ObservationIgnored let keyboard: Keyboard
    @ObservationIgnored private var frameTimer: CADisplayLink?
    @ObservationIgnored private let haptic = UIImpactFeedbackGenerator(style: .light)

    private init() {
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

    /// Start a back trackpad of this size (in that surface's points).
    func startBackPad(_ pad: BackPad, size: CGSize) {
        let mirrored = pad != .practice
        keyboard.setRearScreen(width: size.width, height: size.height, pointsPerMm: Device.pointsPerMM, mirrored: mirrored)
        backPad = pad
    }

    func stopBackPad() {
        keyboard.clearRearScreen()
        backPad = .off
        backFingers = 0
    }

    func rearTouch(id: UInt32, phase: TouchPhase, at p: CGPoint, time: TimeInterval) {
        act(keyboard.rearTouch(id: id, phase: phase, x: p.x, y: p.y, time: time))
        let fingers = keyboard.rearStatus().fingers
        if fingers != backFingers { backFingers = fingers }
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
