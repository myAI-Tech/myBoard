// DuoKeysView.swift: the Duo Keys screen. The phone as a keyboard and trackpad for the Mac.
//
// The shell around the pure parts: `KeyboardLayout.compute` places the keys, `KeysInput.reduce`
// turns touches into events, `NetworkTransport` sends them. `DuoKeysController` holds the state, feeds
// the reducer from a multitouch UIView and a display-link tick, sends pointer motion once per
// frame (coalesced), and plays a haptic tick on key presses.
//
// Look: the black MacBook keyboard. Near-black caps with slightly rounded corners on a darker
// base, crisp light-grey legends, a soft highlight when pressed and a pop-up preview above the
// finger. Whichever layer is not in use (keys or trackpad) dims.
//
// Layer: Shell (SwiftUI + UIKit touches). Map: Docs/ENGINE.md.
// Key types: DuoKeysController, DuoKeysView, KeysTouchSurface.

import SwiftUI
import UIKit
import Observation

/// Privacy-safe link readouts: how often motion goes out, and the round trip to the Mac.
struct LinkStats: Equatable {
    var movesPerSecond = 0
    var roundTripMS: Double?
}

/// The few things the screen draws from the input state. Kept apart from the full state so a
/// moving finger (which changes the state every touch sample) doesn't redraw the keyboard:
/// the screen only updates when one of these changes.
struct KeysShown: Equatable {
    var mode: KeysMode = .keyboard
    var pressed: Set<KeyID> = []
    var capsLock = false, symLayer = false, numLayer = false
}

@Observable
final class DuoKeysController {
    /// The reducer's full state: not observed (it changes on every touch sample).
    @ObservationIgnored private(set) var input = KeysInput()
    /// What the screen shows: observed, and only reassigned when it really changes.
    private(set) var shown = KeysShown()
    /// Pointer motion sent per second, and the link's round trip (privacy-safe: rates only).
    private(set) var stats = LinkStats()
    var layout = KeyboardLayout()
    let link = NetworkTransport()
    let bridge = BLEBridgeTransport()
    /// Which carrier the events go by (Duo Keys settings).
    var kind: TransportKind = TransportKind(rawValue: UserDefaults.standard.string(forKey: "duoKeys.transport") ?? "") ?? .network {
        didSet {
            UserDefaults.standard.set(kind.rawValue, forKey: "duoKeys.transport")
            (oldValue == .network ? link as InputTransport : bridge).stop()
            transport.start()
        }
    }
    var transport: InputTransport { kind == .network ? link : bridge }
    /// Paused: nothing is sent at all (the link stays up).
    var paused = false

    @ObservationIgnored private var link60: CADisplayLink?
    @ObservationIgnored private var moveAcc = (dx: Float(0), dy: Float(0))
    @ObservationIgnored private var scrollAcc = (dx: Float(0), dy: Float(0))
    @ObservationIgnored private let haptic = UIImpactFeedbackGenerator(style: .light)

    var idleDelay: Double {
        get { input.tuning.idleDelay }
        set { input.tuning.idleDelay = min(max(newValue, 0.2), 3); UserDefaults.standard.set(input.tuning.idleDelay, forKey: "duoKeys.idleDelay"); shownTuning += 1 }
    }

    /// Pointer speed (0.5…4) and acceleration (0…2), saved.
    var pointerSpeed: Double {
        get { input.tuning.pointerGain }
        set { input.tuning.pointerGain = min(max(newValue, 0.5), 4); UserDefaults.standard.set(Double(input.tuning.pointerGain), forKey: "duoKeys.pointerSpeed"); shownTuning += 1 }
    }
    var acceleration: Double {
        get { input.tuning.acceleration }
        set { input.tuning.acceleration = min(max(newValue, 0), 2); UserDefaults.standard.set(Double(input.tuning.acceleration), forKey: "duoKeys.acceleration"); shownTuning += 1 }
    }
    /// Bumped when a tuning value changes, so the settings sliders (which read the unobserved
    /// state) redraw.
    private(set) var shownTuning = 0

    init() {
        let d = UserDefaults.standard.double(forKey: "duoKeys.idleDelay")
        if d > 0 { input.tuning.idleDelay = d }
        let g = UserDefaults.standard.double(forKey: "duoKeys.pointerSpeed")
        if g > 0 { input.tuning.pointerGain = g }
        if UserDefaults.standard.object(forKey: "duoKeys.acceleration") != nil {
            input.tuning.acceleration = UserDefaults.standard.double(forKey: "duoKeys.acceleration")
        }
    }

    func start() {
        transport.start()
        haptic.prepare()
        guard link60 == nil else { return }
        let l = CADisplayLink(target: self, selector: #selector(frame(_:)))
        l.add(to: .main, forMode: .common)
        link60 = l
    }

    func stop() {
        link60?.invalidate(); link60 = nil
        transport.stop()
    }

    /// Runs the reducer and carries out what it says.
    func send(_ e: KeysEvent) {
        let (next, out) = KeysInput.reduce(input, e)
        input = next
        let nowShown = KeysShown(mode: next.mode, pressed: next.pressed, capsLock: next.capsLock,
                                 symLayer: next.symLayer, numLayer: next.numLayer)
        if nowShown != shown { shown = nowShown }
        for o in out {
            switch o {
            case .tick: haptic.impactOccurred(intensity: 0.6)
            case .send(.move(let dx, let dy)): moveAcc.dx += dx; moveAcc.dy += dy
            case .send(.scroll(let dx, let dy)): scrollAcc.dx += dx; scrollAcc.dy += dy
            case .send(let ev):
                // Keys and buttons go at once, after any motion still waiting (order matters for drags).
                flushMotion()
                if !paused { transport.send(ev) }
            }
        }
    }

    /// Once per display frame: the tick (idle revert, key repeat) and the readouts.
    @objc private func frame(_ l: CADisplayLink) {
        send(.tick(l.timestamp))
        flushMotion()
        if l.timestamp - statsSince >= 1 {
            let rtt = link.roundTripMS
            stats = LinkStats(movesPerSecond: Int(Double(movesSent) / (l.timestamp - statsSince)), roundTripMS: rtt)
            movesSent = 0; statsSince = l.timestamp
        }
    }

    @ObservationIgnored private var movesSent = 0
    @ObservationIgnored private var statsSince: CFTimeInterval = 0

    /// Sends the motion gathered so far. Called after every batch of touch samples (so the
    /// pointer moves as soon as the finger does, not on the next screen refresh).
    func flushMotion() {
        if paused { moveAcc = (0, 0); scrollAcc = (0, 0); return }
        if moveAcc.dx != 0 || moveAcc.dy != 0 { transport.send(.move(dx: moveAcc.dx, dy: moveAcc.dy)); moveAcc = (0, 0); movesSent += 1 }
        if scrollAcc.dx != 0 || scrollAcc.dy != 0 { transport.send(.scroll(dx: scrollAcc.dx, dy: scrollAcc.dy)); scrollAcc = (0, 0) }
    }
}

/// What Duo Keys needs from its host app: the screen's density and the hinge, if any. A plain
/// value, so Duo Keys can move into its own app with no ties to the rest of this one.
struct DuoKeysDevice: Equatable {
    var pointsPerMM = 6.0
    /// nil: not known yet; false: no hinge (a plain phone or iPad).
    var hasHinge: Bool?
    var isClosed = false
}

struct DuoKeysView: View {
    /// What the host app knows about the device (Duo Keys uses nothing else from it).
    let host: DuoKeysDevice
    /// The close button: shown when Duo Keys is opened from another app, hidden when it is the app.
    var showsClose = true
    @Environment(\.dismiss) private var dismiss
    @State private var controller = DuoKeysController()
    @State private var showSettings = false
    /// The keyboard's size in each posture (the grabber and the Key size slider), saved per
    /// posture. Loaded on first use.
    @State private var sizes: [KeysPosture: Double] = [:]
    /// While the grabber is being dragged: the live size (saved when the drag ends).
    @State private var dragSize: Double?
    private func size(_ p: KeysPosture) -> Double { sizes[p] ?? p.load() }
    private func setSize(_ v: Double, _ p: KeysPosture) {
        let snapped = p.snapped(v)
        sizes[p] = snapped
        p.save(snapped)
    }
    @AppStorage("duoKeys.splitOnPad") private var splitOnPad = true
    /// Phone layout: sideways with the split board (locks landscape), or one-handed (locks portrait).
    @AppStorage("duoKeys.oneHanded") private var oneHanded = false
    @AppStorage("duoKeys.dock") private var dock = KeyDock.right.rawValue
    @AppStorage("duoKeys.oneHandedOnPad") private var oneHandedOnPad = false

    static let base = Color(red: 0.035, green: 0.035, blue: 0.04)
    static let cap = Color(red: 0.11, green: 0.11, blue: 0.12)
    static let capPressed = Color(red: 0.25, green: 0.25, blue: 0.27)
    static let legend = Color(red: 0.86, green: 0.86, blue: 0.88)

    var body: some View {
        GeometryReader { proxy in
            let division = proxy.reservedRegions(kind: .division, options: .includeInactive, layoutDirectionBehavior: .fixed).first
            let hinge = division?.frame ?? Self.fakeHinge(proxy.size)
            let device = DeviceClass.pick(isPad: UIDevice.current.userInterfaceIdiom == .pad, hasDivision: hinge != nil,
                                          host: closedDuo ? .reading(hasHinge: true, isClosed: true) : host)
            // Keep the top bar out of the camera cutout and the screen's rounded corners: the
            // window's safe area (we draw under it) and any occlusion the system reports.
            let insets = Self.windowInsets
            let full = CGRect(origin: .zero, size: proxy.size)
            // Upright, the top inset is the Dynamic Island: start below it.
            let bounds = full.inset(by: UIEdgeInsets(top: insets.top, left: 0, bottom: 0, right: 0))
            // The keys avoid only the real cutout (the system's occlusion region). The top bar also
            // keeps out of the safe area's side strips; making the keys avoid those too pushed the
            // whole board in by the inset and left a wide empty band.
            let cutouts = proxy.reservedRegions(kind: .occlusion, options: .includeInactive, layoutDirectionBehavior: .fixed).map(\.frame)
                + Self.fakeCutout(full)
            let barAvoid = [CGRect(x: 0, y: 0, width: insets.left, height: full.height),
                            CGRect(x: full.width - insets.right, y: 0, width: insets.right, height: full.height)]
                .filter { $0.width > 0 } + cutouts
            let layout = KeyboardLayout.compute(bounds: bounds, hinge: hinge,
                                                device: device, keyboardFraction: dragSize ?? size(KeysPosture.of(bounds: bounds, hinge: hinge, device: device, oneHandedOnPad: oneHandedOnPad)),
                                                split: splitOnPad,
                                                pointsPerMM: host.pointsPerMM, dock: KeyDock(rawValue: dock) ?? .right,
                                                oneHandedOnPad: oneHandedOnPad, avoid: cutouts, barAvoid: barAvoid, showsClose: showsClose)
            let _ = { controller.layout = layout }()
            ZStack(alignment: .topLeading) {
                Color.black
                surfaces(layout)
                keys(layout)
                KeysTouchSurface(controller: controller)
                grabber(layout)
                previews(layout)
                topBar(layout)
            }
            .coordinateSpace(name: "duoKeys")
        }
        .ignoresSafeArea()
        .statusBarHidden()
        .onAppear {
            controller.start()
            lockOrientation()
            #if DEBUG
            // Screenshot hooks: `-duoKeysMode trackpad`, `-duoKeysPress "f,j"` (show keys held).
            if UserDefaults.standard.string(forKey: "duoKeysMode") == "trackpad" { controller.send(.chooseMode(.trackpad)) }
            if let s = UserDefaults.standard.string(forKey: "duoKeysPress") {
                for (i, k) in s.split(separator: ",").compactMap({ KeyID(rawValue: String($0)) }).enumerated() {
                    controller.send(.touch(id: 900 + i, phase: .began, at: .zero, time: 0, zone: .key(k)))
                }
            }
            #endif
        }
        .onDisappear { controller.stop(); OrientationLock.set(nil) }
        .onChange(of: oneHanded) { lockOrientation() }
        .onChange(of: closedDuo) { lockOrientation() }
        .overlay {
            // Never a silent spinner: if iOS said no to Local Network, say so over the board.
            if controller.link.status == .localNetworkDenied && controller.kind == .network {
                VStack(spacing: 10) {
                    Image(systemName: "wifi.exclamationmark").font(.title)
                    Text(PrivacyText.localNetworkDenied).multilineTextAlignment(.center)
                    HStack {
                        Button("Open Settings") {
                            if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
                        }
                        .buttonStyle(.borderedProminent)
                        Button("Try again") { controller.link.retry() }.buttonStyle(.bordered)
                    }
                }
                .padding(18)
                .frame(maxWidth: 380)
                .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16))
                .environment(\.colorScheme, .dark)
            }
        }
        .sheet(isPresented: $showSettings) { settings }
    }

    /// On a plain iPhone: sideways for the split board, upright for one-handed. The Duo and iPad
    /// turn freely (the Duo lies flat; an iPad picks its layout from how it is held).
    private func lockOrientation() {
        // An open Duo lies flat and turns freely; closed, its outer screen is a slab like any phone.
        guard UIDevice.current.userInterfaceIdiom == .phone, host.hasHinge != true || closedDuo else { return }
        #if DEBUG
        if UserDefaults.standard.bool(forKey: "duoKeysNoLock") || UserDefaults.standard.bool(forKey: "duoKeysFakeHinge") { return }
        #endif
        OrientationLock.set(oneHanded ? .portrait : .landscape)
    }

    /// The Duo folded shut: only its smaller, wider outer screen is in use. It gets the sideways
    /// split board with more of the height for keys (at least 65%).
    private var closedDuo: Bool {
        #if DEBUG
        // Screenshot hook: `-duoKeysClosed YES` lays out for the closed Duo's outer screen.
        if UserDefaults.standard.bool(forKey: "duoKeysClosed") { return true }
        #endif
        return host.hasHinge == true && host.isClosed
    }

    /// The window's safe-area insets (the camera cutout, rounded corners). This view ignores the
    /// safe area to use the whole screen, so it asks the window directly.
    private static var windowInsets: UIEdgeInsets {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.first?.keyWindow?.safeAreaInsets ?? .zero
    }

    /// Screenshot hook: `-duoKeysFakeCutout br` pretends there's a 40 pt camera hole in that
    /// corner (tl, tr, bl, br).
    private static func fakeCutout(_ full: CGRect) -> [CGRect] {
        #if DEBUG
        guard let c = UserDefaults.standard.string(forKey: "duoKeysFakeCutout") else { return [] }
        let s: CGFloat = 40
        return [CGRect(x: c.hasSuffix("r") ? full.maxX - s : 0, y: c.hasPrefix("b") ? full.maxY - s : 0, width: s, height: s)]
        #else
        return []
        #endif
    }

    /// Screenshot hook: `-duoKeysFakeHinge YES` stands in a hinge down the middle, since the
    /// Simulator reports no division region for the Duo.
    static func fakeHinge(_ size: CGSize) -> CGRect? {
        #if DEBUG
        if UserDefaults.standard.bool(forKey: "duoKeysFakeHinge") {
            return CGRect(x: size.width / 2 - 12, y: 0, width: 24, height: size.height)
        }
        #endif
        return nil
    }

    // MARK: Drawing

    /// The board bases, the hinge strip and the trackpad area.
    @ViewBuilder
    private func surfaces(_ l: KeyboardLayout) -> some View {
        let trackOn = controller.shown.mode == .trackpad
        ForEach([KeyHalf.left, .right], id: \.self) { h in
            let r = l.boardRect(h).insetBy(dx: -l.pitch * 0.12, dy: -l.pitch * 0.12)
            if !r.isNull {
                RoundedRectangle(cornerRadius: l.pitch * 0.18).fill(Self.base)
                    .overlay(RoundedRectangle(cornerRadius: l.pitch * 0.18).stroke(Color.white.opacity(0.06), lineWidth: 1))
                    .frame(width: r.width, height: r.height).offset(x: r.minX, y: r.minY)
            }
        }
        if let t = l.trackArea {
            RoundedRectangle(cornerRadius: 14).fill(Color.white.opacity(trackOn ? 0.07 : 0.025))
                .overlay(Text("Trackpad").font(.caption.weight(.medium)).foregroundStyle(.white.opacity(trackOn ? 0.5 : 0.18)))
                .frame(width: t.width - 16, height: t.height - 16).offset(x: t.minX + 8, y: t.minY + 8)
        }
        if let s = l.strip {
            Capsule().fill(Color.white.opacity(trackOn ? 0.16 : 0.05))
                .frame(width: max(4, s.width * 0.25), height: s.height * 0.8)
                .position(x: s.midX, y: s.midY)
        }
        if let h = l.hinge {
            Capsule().fill(Color.white.opacity(trackOn ? 0.16 : 0.05))
                .frame(width: max(4, min(h.width, h.height) * 0.3), height: max(h.height, h.width) * 0.6)
                .rotationEffect(h.width > h.height ? .degrees(90) : .zero)
                .position(x: h.midX, y: h.midY)
        }
        if let note = l.note {
            Text(note).font(.caption).foregroundStyle(.white.opacity(0.45))
                .position(x: l.topBar.midX, y: (l.trackArea?.midY ?? 120) + 24)
        }
    }

    private func keys(_ l: KeyboardLayout) -> some View {
        let dim = controller.shown.mode == .trackpad
        let pressed = controller.shown.pressed
        let caps = controller.shown.capsLock, sym = controller.shown.symLayer
        return ZStack(alignment: .topLeading) {
            ForEach(Array(l.keys.enumerated()), id: \.offset) { _, k in
                let down = pressed.contains(k.key)
                let lit = (k.key == .shift && caps) || (k.key == .sym && sym) || (k.key == .num && controller.shown.numLayer)
                RoundedRectangle(cornerRadius: l.pitch * 0.12)
                    .fill(down ? Self.capPressed : Self.cap)
                    .overlay(alignment: .topLeading) {
                        // A tiny lamp on Shift (caps lock) and Sym, like the caps-lock light.
                        if k.key == .shift || k.key == .sym || k.key == .num {
                            Circle().fill(lit ? Color.green.opacity(0.9) : Color.white.opacity(0.12))
                                .frame(width: 4, height: 4).padding(l.pitch * 0.1)
                        }
                    }
                    .overlay(
                        Text(legend(k.key, sym: sym, caps: caps))
                            .font(.system(size: legendSize(k.key, l.pitch), weight: .regular, design: .default))
                            .foregroundStyle(Self.legend)
                            .minimumScaleFactor(0.5)
                            .lineLimit(1)
                            .padding(.horizontal, 3)
                    )
                    .shadow(color: .black.opacity(0.6), radius: 0, x: 0, y: down ? 0 : 1.5)
                    .frame(width: k.rect.width, height: k.rect.height)
                    .offset(x: k.rect.minX, y: k.rect.minY + (down ? 1 : 0))
            }
        }
        .opacity(dim ? 0.3 : 1)
        .animation(.easeOut(duration: 0.15), value: dim)
        .allowsHitTesting(false)
    }

    /// The pop-up preview above each held character key.
    private func previews(_ l: KeyboardLayout) -> some View {
        let sym = controller.shown.symLayer, caps = controller.shown.capsLock
        let held = controller.shown.pressed.filter { !$0.isModifier && ![.space, .sym, .num, .enter, .backspace, .tab, .esc].contains($0) }
        return ZStack(alignment: .topLeading) {
            if controller.shown.mode == .keyboard {
                ForEach(Array(held), id: \.self) { key in
                    if let f = l.keys.first(where: { $0.key == key }) {
                        let w = f.rect.width * 1.35, h = f.rect.height * 1.3
                        RoundedRectangle(cornerRadius: l.pitch * 0.16).fill(Self.capPressed)
                            .overlay(Text(legend(key, sym: sym, caps: caps)).font(.system(size: l.pitch * 0.5)).foregroundStyle(.white))
                            .shadow(color: .black.opacity(0.5), radius: 6, y: 3)
                            .frame(width: w, height: h)
                            .offset(x: f.rect.midX - w / 2, y: f.rect.minY - h - 6)
                    }
                }
            }
        }
        .allowsHitTesting(false)
    }

    private func legend(_ k: KeyID, sym: Bool, caps: Bool) -> String {
        if controller.shown.numLayer, let n = k.number { return n.legend }
        if sym, let s = k.symbolLegend { return s }
        // Shift held (or caps): numbers and punctuation show what they'll type.
        if caps || controller.shown.pressed.contains(.shift), let s = k.shiftedLegend { return s }
        let t = k.legend
        return k.rawValue.count == 1 && !caps ? t.lowercased() : t
    }

    private func legendSize(_ k: KeyID, _ pitch: CGFloat) -> CGFloat {
        k.legend.count > 1 && !["⌫", "⇧", "⌘", "⌥", "◀", "▼", "▶", "▲"].contains(k.legend) ? pitch * 0.2 : pitch * 0.34
    }

    // MARK: Top bar

    private func topBar(_ l: KeyboardLayout) -> some View {
        let mode = controller.shown.mode
        let b = l.bar
        let dim = Color.white.opacity(0.8)
        return ZStack(alignment: .topLeading) {
            Rectangle().fill(Color(white: 0.06)).frame(width: l.topBar.width, height: l.topBar.height).allowsHitTesting(false)
            // The click buttons are drawn here, but pressed through the touch surface underneath
            // (so a press can turn into a drag).
            ForEach([(b.leftClick, "L"), (b.rightClick, "R")], id: \.1) { r, name in
                RoundedRectangle(cornerRadius: 8).fill(Color.white.opacity(mode == .trackpad ? 0.14 : 0.08))
                    .overlay(Text(b.clicksWide ? "\(name)-click" : name).font(.caption.weight(.semibold)).foregroundStyle(dim))
                    .place(r)
                    .allowsHitTesting(false)
            }
            if let c = b.close {
                Button { dismiss() } label: { Image(systemName: "xmark").font(.body.weight(.semibold)).frame(width: c.width, height: c.height) }
                    .foregroundStyle(dim).offset(x: c.minX, y: c.minY)
            }
            Picker("Mode", selection: Binding(get: { mode }, set: { controller.send(.chooseMode($0)) })) {
                if b.modeWide { Text("Keyboard").tag(KeysMode.keyboard) } else { Image(systemName: "keyboard").tag(KeysMode.keyboard) }
                if b.modeWide { Text("Trackpad").tag(KeysMode.trackpad) } else { Image(systemName: "hand.point.up.left").tag(KeysMode.trackpad) }
            }
            .pickerStyle(.segmented)
            .frame(width: b.mode.width).offset(x: b.mode.minX, y: b.mode.midY - 16)
            if let d = b.dock {
                // Quick toggle: dock the one-handed board to the other side.
                Button { dock = (l.dock == .left ? KeyDock.right : .left).rawValue } label: {
                    Image(systemName: l.dock == .left ? "keyboard.onehanded.right" : "keyboard.onehanded.left")
                        .frame(width: d.width, height: d.height)
                }
                .foregroundStyle(dim).offset(x: d.minX, y: d.minY)
            }
            // Status: the dot always; the words when there's room. Any of it opens settings.
            Button { showSettings = true } label: {
                HStack(spacing: 6) {
                    Circle().fill(controller.paused ? Color.yellow : controller.transport.isConnected ? Color.green : Color.orange)
                        .frame(width: 8, height: 8).frame(width: b.dot.width)
                    if b.status.width > 0 { statusLabel.frame(maxWidth: b.status.width - 6, alignment: .leading) }
                }
                .frame(width: b.dot.width + b.status.width, height: b.dot.height, alignment: .leading)
            }
            .offset(x: b.dot.minX, y: b.dot.minY)
            Button { showSettings = true } label: { Image(systemName: "gearshape.fill").frame(width: b.gear.width, height: b.gear.height) }
                .foregroundStyle(dim).offset(x: b.gear.minX, y: b.gear.minY)
        }
        .buttonStyle(.plain)
        .frame(width: l.topBar.maxX, height: l.topBar.height, alignment: .topLeading)
        .environment(\.colorScheme, .dark)
    }

    /// The words next to the status dot: a "pair" call to action when a Mac is waiting.
    @ViewBuilder private var statusLabel: some View {
        if case .found = controller.link.status, controller.kind == .network {
            Text(controller.transport.statusText).font(.caption.weight(.semibold)).lineLimit(1).truncationMode(.tail)
                .padding(.horizontal, 10).padding(.vertical, 5)
                .background(Color.accentColor, in: Capsule()).foregroundStyle(.white)
        } else {
            Text(controller.transport.statusText).font(.caption).lineLimit(1).truncationMode(.tail)
                .foregroundStyle(.white.opacity(0.7))
        }
    }

    /// The pill on the board's edge: drag to resize the keyboard (keys and legends scale with
    /// it), double-tap to reset. The trackpad gets whatever space is left.
    private func grabber(_ l: KeyboardLayout) -> some View {
        let r = l.handle
        let p = l.posture
        return Capsule().fill(Color.white.opacity(dragSize == nil ? 0.28 : 0.55))
            .frame(width: p.resizesWidth ? 5 : 44, height: p.resizesWidth ? 44 : 5)
            .frame(width: r.width + 24, height: r.height + 24)   // a bigger target than it looks
            .contentShape(Rectangle())
            .offset(x: r.minX - 12, y: r.minY - 12)
            .gesture(DragGesture(minimumDistance: 2, coordinateSpace: .named("duoKeys"))
                .onChanged { g in dragSize = l.size(forHandleAt: g.location) }
                .onEnded { g in setSize(l.size(forHandleAt: g.location), p); dragSize = nil })
            .simultaneousGesture(TapGesture(count: 2).onEnded { setSize(p.defaultSize, p) })
            .opacity(l.handle == .zero ? 0 : 1)
    }

    // MARK: Settings and pairing

    /// Shown when iOS refused Local Network access: what it's for, and a way to turn it on.
    private var localNetworkDenied: some View {
        Section {
            Text(PrivacyText.localNetworkDenied)
            Text("Turn on Local Network for this app in Settings, then come back.").font(.footnote).foregroundStyle(.secondary)
            Button("Open Settings") {
                if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
            }
            Button("Try again") { controller.link.retry() }
        }
    }

    @State private var code = ""
    @State private var address = ""

    private var settings: some View {
        NavigationStack {
            Form {
                if controller.link.status == .localNetworkDenied { localNetworkDenied }
                Section("Pair with your Mac") {
                    Text(controller.link.status.text).font(.footnote).foregroundStyle(.secondary)
                    TextField("6-digit code from the Mac's menu bar", text: $code).keyboardType(.numberPad)
                    if controller.link.macs.isEmpty && controller.link.status != .localNetworkDenied {
                        Text("Open DuoKeys on your Mac (same Wi-Fi). It shows a 6-digit code in the menu bar.").foregroundStyle(.secondary)
                    }
                    ForEach(controller.link.macs) { mac in
                        HStack {
                            Image(systemName: "laptopcomputer")
                            Text(mac.name)
                            Spacer()
                            Button("Connect") { controller.link.connect(mac, code: code); showSettings = false }
                                .buttonStyle(.borderedProminent)
                                .disabled(!Pairing.isWellFormed(code))
                        }
                    }
                    if controller.link.status.isConnected {
                        Toggle("Pause (send nothing)", isOn: Binding(get: { controller.paused }, set: { controller.paused = $0 }))
                        Button("Disconnect", role: .destructive) { controller.link.disconnect() }
                    }
                }
                Section("Connect by") {
                    Picker("Connect by", selection: Binding(get: { controller.kind }, set: { controller.kind = $0 })) {
                        ForEach(TransportKind.allCases) { Text($0.title).tag($0) }
                    }
                    .pickerStyle(.inline)
                    .labelsHidden()
                    if controller.kind == .bleBridge {
                        Text("A small USB dongle that your computer sees as an ordinary keyboard and mouse: no software on the computer, any OS. Its protocol is ready; the dongle itself isn't built yet.")
                            .font(.footnote).foregroundStyle(.secondary)
                    }
                }
                Section {
                    TextField("Mac address, like 192.168.1.20:57007", text: $address)
                        .keyboardType(.numbersAndPunctuation).autocorrectionDisabled().textInputAutocapitalization(.never)
                    Button("Connect by address") { controller.link.connect(address: address, code: code); showSettings = false }
                        .disabled(!Pairing.isWellFormed(code) || address.isEmpty)
                } header: { Text("Connect by address") } footer: {
                    Text("If your Mac doesn't appear above (some networks block discovery), type the address shown in the Mac's menu.")
                }
                Section("Privacy") {
                    ForEach(PrivacyText.points, id: \.self) { Label($0, systemImage: "lock.shield").font(.footnote) }
                }
                Section("Trackpad") {
                    let _ = controller.shownTuning
                    LabeledContent("Pointer speed", value: String(format: "%.1f×", controller.pointerSpeed))
                    Slider(value: Binding(get: { controller.pointerSpeed }, set: { controller.pointerSpeed = $0 }), in: 0.5...4, step: 0.1)
                    LabeledContent("Acceleration", value: String(format: "%.0f%%", controller.acceleration * 100))
                    Slider(value: Binding(get: { controller.acceleration }, set: { controller.acceleration = $0 }), in: 0...2, step: 0.1)
                    if controller.transport.isConnected {
                        LabeledContent("Link", value: (controller.stats.roundTripMS.map { String(format: "%.0f ms round trip", $0) } ?? "measuring…")
                                       + " · \(controller.stats.movesPerSecond) moves/s")
                            .font(.footnote)
                    }
                    LabeledContent("Back to keys after", value: String(format: "%.1f s", controller.idleDelay))
                    Slider(value: Binding(get: { controller.idleDelay }, set: { controller.idleDelay = $0 }), in: 0.2...3, step: 0.1)
                }
                Section("Layout") {
                    if UIDevice.current.userInterfaceIdiom == .phone {
                        Picker("On this phone", selection: $oneHanded) {
                            Text("Sideways, split").tag(false)
                            Text("One-handed").tag(true)
                        }
                    } else {
                        Toggle("One-handed when upright", isOn: $oneHandedOnPad)
                    }
                    Picker("One-handed side", selection: $dock) {
                        Text("Left").tag(KeyDock.left.rawValue)
                        Text("Right").tag(KeyDock.right.rawValue)
                    }
                    .pickerStyle(.segmented)
                }
                Section("Keyboard") {
                    let p = controller.layout.posture
                    LabeledContent("Key size", value: "\(Int(size(p) * 100))% of the \(p.resizesWidth ? "width" : "height")")
                    Slider(value: Binding(get: { size(p) }, set: { setSize($0, p) }), in: p.range)
                    Text("Or drag the grabber on the keyboard's edge; double-tap it to reset. Each way of holding the device keeps its own size.")
                        .font(.footnote).foregroundStyle(.secondary)
                    if UIDevice.current.userInterfaceIdiom == .pad { Toggle("Split keyboard", isOn: $splitOnPad) }
                }
            }
            .navigationTitle("Duo Keys")
            .toolbar { Button("Done") { showSettings = false } }
        }
    }
}

/// A clear UIView over the board that reports every touch (multitouch) to the controller,
/// with the zone each touch started in.
struct KeysTouchSurface: UIViewRepresentable {
    let controller: DuoKeysController

    func makeUIView(context: Context) -> SurfaceView {
        let v = SurfaceView()
        v.controller = controller
        v.isMultipleTouchEnabled = true
        v.backgroundColor = .clear
        return v
    }

    func updateUIView(_ v: SurfaceView, context: Context) { v.controller = controller }

    final class SurfaceView: UIView {
        weak var controller: DuoKeysController?
        /// Each touch's id (UITouch objects live for the whole touch, so their identity works).
        private var ids: [ObjectIdentifier: Int] = [:]
        private var nextID = 0

        private func feed(_ touches: Set<UITouch>, _ phase: TouchPhase, _ event: UIEvent? = nil) {
            guard let c = controller else { return }
            for t in touches {
                let key = ObjectIdentifier(t)
                if phase == .began { nextID += 1; ids[key] = nextID }
                guard let id = ids[key] else { continue }
                // Every sample the screen took since the last call (120 Hz+ on some screens),
                // not just the latest: smoother, more accurate motion.
                let samples = phase == .moved ? (event?.coalescedTouches(for: t) ?? [t]) : [t]
                for s in samples {
                    let p = s.location(in: self)
                    c.send(.touch(id: id, phase: phase, at: p, time: s.timestamp, zone: c.layout.zone(at: p)))
                }
                if phase == .ended || phase == .cancelled { ids[key] = nil }
            }
            // Send this batch's motion now.
            c.flushMotion()
        }

        override func touchesBegan(_ t: Set<UITouch>, with e: UIEvent?) { feed(t, .began) }
        override func touchesMoved(_ t: Set<UITouch>, with e: UIEvent?) { feed(t, .moved, e) }
        override func touchesEnded(_ t: Set<UITouch>, with e: UIEvent?) { feed(t, .ended) }
        override func touchesCancelled(_ t: Set<UITouch>, with e: UIEvent?) { feed(t, .cancelled) }
    }
}


private extension View {
    /// Sizes a view to `r` and moves it there (top-bar items are placed by the pure TopBar).
    func place(_ r: CGRect) -> some View { frame(width: r.width, height: r.height).offset(x: r.minX, y: r.minY) }
}
