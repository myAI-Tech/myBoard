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
    /// Arranging the board (moving, resizing, splitting): touches arrange instead of type.
    var arranging = false
    /// While arranging: the palette of pieces to add is open (the Arrange bar's +).
    var showPalette = false
    /// The style the board had before Free edit, to go back to.
    @ObservationIgnored private var beforeFree: (mode: BoardMode?, fan: Bool?)?

    /// Free edit: a plain flat board, moved and sized wherever it's dragged, out of any style
    /// (no mode, no arc or sweep).
    var freeEdit: Bool { arrangement.mode == nil && arrangement.fan == false }

    /// Into Free edit, or back to the style the board had before it.
    func toggleFreeEdit() {
        if freeEdit {
            let before = beforeFree ?? (mode: nil, fan: nil)
            arrange(with: { $0.mode = before.mode; $0.fan = before.fan; $0.dx = 0; $0.dy = 0 })
            beforeFree = nil
        } else {
            beforeFree = (arrangement.mode, arrangement.fan)
            arrange(with: { $0.mode = nil; $0.fan = false })
        }
    }

    @ObservationIgnored let keyboard: Keyboard
    @ObservationIgnored private var frameTimer: CADisplayLink?
    @ObservationIgnored private let haptic = UIImpactFeedbackGenerator(style: .light)

    /// Shift as a toggle: tap it and the next key is shifted (two taps still lock caps).
    var shiftToggles: Bool = UserDefaults.standard.bool(forKey: "shiftToggles") {
        didSet {
            UserDefaults.standard.set(shiftToggles, forKey: "shiftToggles")
            keyboard.setShiftToggles(on: shiftToggles)
        }
    }

    /// Swipe typing on every style: slide across the letters to type a word (core/src/glide.rs).
    /// Always on in Hex.
    var swipeTyping: Bool = UserDefaults.standard.bool(forKey: "swipeTyping") {
        didSet {
            UserDefaults.standard.set(swipeTyping, forKey: "swipeTyping")
            keyboard.setSwipeTyping(on: swipeTyping)
            picture = keyboard.picture()
        }
    }

    /// The styles holding Q goes round ("Next style", core/src/holds.rs), saved by name.
    /// Never chosen: the core's own (the sweep, Hex, the plain board).
    var quickStyles: [BoardMode] = [] {
        didSet {
            UserDefaults.standard.set(quickStyles.map { "\($0)" }, forKey: "quickStyles")
            keyboard.setQuickStyles(styles: quickStyles)
        }
    }

    private init() {
        keyboard = Keyboard(posture: .slab)
        keyboard.setShiftToggles(on: UserDefaults.standard.bool(forKey: "shiftToggles"))
        keyboard.setSwipeTyping(on: UserDefaults.standard.bool(forKey: "swipeTyping"))
        if let saved = UserDefaults.standard.stringArray(forKey: "quickStyles") {
            keyboard.setQuickStyles(styles: saved.compactMap { name in BoardMode.all.first { "\($0)" == name } })
        }
        look = keyboard.look()
        picture = keyboard.picture()
        quickStyles = keyboard.quickStyles()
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
        wide = screen.width > screen.height
        // Each posture and orientation keeps its own arrangement.
        keyboard.setArrangement(posture: posture, arrangement: Arrangements.load(posture, wide: wide))
        keyboard.setPosture(posture: posture)
        keyboard.setScreen(screen: screen)
        picture = keyboard.picture()
        positionChanged()
    }

    // MARK: A computer per position (Positions.swift)

    /// The position now ("duoClosed.sideways").
    private(set) var position = ""

    /// Turned, opened, closed or flipped: switch to the computer chosen for this position.
    func positionChanged() {
        let now = Positions.current(keyboard.posture())
        guard now != position else { return }
        position = now
        if let name = Positions.computer(for: now), name != connection.currentName, Keychain.key(for: name) != nil {
            connection.connect(named: name)
        }
    }

    // MARK: Arranging (Arrange.swift)

    /// Sideways (true) or upright: arrangements are kept apart for each.
    @ObservationIgnored private var wide = true

    /// How the board for the current posture is arranged.
    var arrangement: Arrangement { Arrangements.load(keyboard.posture(), wide: wide) ?? .asDesigned }

    /// Arrange the current posture's board this way, and keep it.
    func arrange(_ a: Arrangement) {
        let p = keyboard.posture()
        keyboard.setArrangement(posture: p, arrangement: a)
        Arrangements.save(a, for: p, wide: wide)
        picture = keyboard.picture()
    }

    /// Change one thing about the arrangement.
    func arrange(with change: (inout Arrangement) -> Void) {
        var a = arrangement
        change(&a)
        arrange(a)
    }

    /// Back to how the board file has it.
    func resetArrangement() {
        let p = keyboard.posture()
        keyboard.setArrangement(posture: p, arrangement: nil)
        Arrangements.save(nil, for: p, wide: wide)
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
        BackCamera.shared.touched() // keeps the camera from timing out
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
        // The G+H or 1+0 handles moved the board: keep it.
        if r.arranged {
            let p = keyboard.posture()
            Arrangements.save(keyboard.arrangement(posture: p), for: p, wide: wide)
        }
    }
}
