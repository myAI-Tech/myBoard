// KeyboardScreen.swift: the one screen. Draws the board the core laid out, the top bar, and
// lays the touch surface over it all (or, while arranging, the arrange surface).
//
// The look is all glass: no plate under the keys. Each key sits in its own shallow well in
// the glass, and trackpad areas are faintly etched into the same glass.
//
// Nothing here decides a position or a colour: key frames, legends, the trackpad and the bar
// come from `Picture`, colours and sizes from `Look` (both from the core, which reads
// style/boards and style/themes).

import SwiftUI
import UIKit

struct KeyboardScreen: View {
    @State private var model = KeyboardModel.shared
    @State private var showBackPad = false
    @State private var showPairing = false
    @State private var isClosedDuo = false
    /// The wider of the left and right safe-area insets (rounded corners, the camera): the top
    /// bar's buttons keep out of it; the keys only avoid the real cutout.
    @State private var sideInset: CGFloat = 0
    /// The status bar's height (0 sideways, where iOS hides it on iPhone).
    @State private var topInset: CGFloat = 0
    /// Keep the status bar, so the Dynamic Island goes on showing what's playing, timers and
    /// the like: the board starts below it. Off gives the keys the whole glass.
    @AppStorage("showIsland") private var showIsland = true
    /// The closed Duo's island, opened into its controls (a tap opens and closes it).
    @State private var islandOpen = false
    /// How far the island is being dragged right now, before it's put down.
    @State private var islandDrag: CGSize = .zero

    var body: some View {
        GeometryReader { proxy in
            // The Duo's hinge and any camera cutout, as iOS reports them (docs/DEVICE_NOTES.md).
            let hinge = proxy.reservedRegions(kind: .division, options: .includeInactive, layoutDirectionBehavior: .fixed).first?.frame
            let cutouts = proxy.reservedRegions(kind: .occlusion, options: .includeInactive, layoutDirectionBehavior: .fixed).map(\.frame)
            let screen = ScreenInfo(width: proxy.size.width, height: proxy.size.height, pointsPerMm: Device.pointsPerMM,
                                    hinge: hinge.map(Frame.init), cutouts: cutouts.map(Frame.init))
            let posture = Device.posture(isPad: Device.isPad, hasDivision: hinge != nil, isClosedDuo: isClosedDuo,
                                         rearTrackpad: model.rearTrackpad, landscape: proxy.size.width > proxy.size.height)

            ZStack(alignment: .topLeading) {
                Color(model.look.background)
                glass
                board
                if model.arranging {
                    ArrangeOutline(model: model)
                    ArrangeSurface(model: model)
                    ArrangeSpots(model: model)
                } else {
                    // Outlined while G+H or 1+0 are held as handles (handles.rs).
                    if model.picture.handles { ArrangeOutline(model: model) }
                    TouchSurface(model: model)
                }
                topBar
                cameraMenu
            }
            // Lay out again whenever the screen (size, rotation, hinge) or posture changes.
            .onChange(of: screen, initial: true) { model.update(screen: screen, posture: posture) }
            .onChange(of: posture) { model.update(screen: screen, posture: posture) }
        }
        // With the status bar shown, everything starts below it (the core sees a shorter screen).
        .padding(.top, showIsland ? topInset : 0)
        .ignoresSafeArea()
        // Measured here, outside `ignoresSafeArea` (inside it's 0). Don't ask the UIKit window
        // for it while drawing: that made SwiftUI drop part of the update, so Arrange showed
        // its bar but the keys still typed.
        .onGeometryChange(for: CGFloat.self) { max($0.safeAreaInsets.leading, $0.safeAreaInsets.trailing) } action: { sideInset = $0 }
        .onGeometryChange(for: CGFloat.self) { $0.safeAreaInsets.top } action: { topInset = $0 }
        // Hiding the status bar also hides the Dynamic Island's Live Activities (Music, timers).
        .statusBarHidden(!showIsland)
        // Light status bar text on the dark glass.
        .preferredColorScheme(.dark)
        // A swipe up from the bottom edge (typing on the bottom row, or the trackpad) mustn't
        // close the app: the system asks for a second swipe first, and the home bar hides.
        .defersSystemGestures(on: .all)
        .persistentSystemOverlays(.hidden)
        .onHingeChange { _, context in isClosedDuo = context.hinge?.status == .closed }
        .onAppear { model.start() }
        .onDisappear { model.stop() }
        // Leaving the app turns the camera off; coming back doesn't turn it on by itself.
        // Back in front: the switcher widget may have picked another computer.
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didBecomeActiveNotification)) { _ in
            model.connection.useDefault()
        }
        // Flipped over (same size, so no relayout): maybe another computer for this position.
        .onReceive(NotificationCenter.default.publisher(for: UIDevice.orientationDidChangeNotification)) { _ in
            model.positionChanged()
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)) { _ in
            BackCamera.shared.turnOff()
        }
        .sheet(isPresented: $showPairing) { PairSheet(connection: model.connection) }
        // A pairing link from outside the app opens the sheet, filled in.
        .onChange(of: model.connection.offered) { if model.connection.offered != nil { showPairing = true } }
        .fullScreenCover(isPresented: $showBackPad) { BackPadTest(model: model) }
        .overlay { if model.connection.status == .localNetworkDenied { localNetworkOff } }
    }

    // MARK: The glass and the board

    /// The whole surface is one sheet of glass: a faint sheen from the top, catching the light.
    private var glass: some View {
        LinearGradient(colors: [Color.white.opacity(0.045), .clear], startPoint: .top, endPoint: .center)
            .allowsHitTesting(false)
    }

    private var board: some View {
        let pic = model.picture
        let look = model.look
        let pitch = pic.pitch
        return ZStack(alignment: .topLeading) {
            // Trackpad areas, etched into the glass; brighter while the surface is a trackpad.
            ForEach(Array(pic.trackpad.enumerated()), id: \.offset) { _, area in
                let shape = RoundedRectangle(cornerRadius: 14)
                shape.fill(Color.white.opacity(pic.trackpadMode ? 0.06 : 0.02))
                    .overlay(shape.strokeBorder(Color.white.opacity(pic.trackpadMode ? 0.16 : 0.07), lineWidth: 1))
                    .place(area.rect.insetBy(dx: 6, dy: 6))
            }
            // Tiles' buttons (Touch Bar keys, gesture keys): small caps etched into the glass.
            ForEach(Array(pic.tiles.flatMap(\.buttons).enumerated()), id: \.offset) { _, b in
                let shape = RoundedRectangle(cornerRadius: pitch * look.corner)
                shape.fill(Color.white.opacity(0.05))
                    .overlay(shape.strokeBorder(Color.white.opacity(0.1), lineWidth: 0.5))
                    .overlay {
                        // A gesture key: its symbol, big, with its word under it. A Touch Bar
                        // key: its name.
                        VStack(spacing: 2) {
                            if let symbol = b.symbol {
                                Image(systemName: symbol).font(.system(size: pitch * 0.38))
                                Text(b.label).font(.system(size: pitch * 0.18))
                            } else {
                                Text(b.label).font(.system(size: pitch * look.labelSize))
                            }
                        }
                        .foregroundStyle(Color(look.legend).opacity(0.85))
                        .minimumScaleFactor(0.5)
                        .lineLimit(1)
                        .padding(2)
                    }
                    .place(b.frame.rect)
            }
            // Each key in its well.
            ForEach(Array(pic.caps.enumerated()), id: \.offset) { _, cap in
                KeyCap(cap: cap, look: look, pitch: pitch)
            }
            .opacity(pic.trackpadMode ? look.dimmedLayer : 1)
            .animation(.easeOut(duration: 0.15), value: pic.trackpadMode)
            // The pointing stick: a red ring (round the camera, or wherever it was dragged),
            // like the nub on a laptop's keys. Drawn over the keys, so it's never hidden. Hold
            // it and roll your finger to steer; tap it to click.
            if let stick = pic.stick {
                Circle().strokeBorder(Color(red: 0.86, green: 0.1, blue: 0.12), lineWidth: 4)
                    .place(stick.rect)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity) // the whole screen (see `place`)
        .allowsHitTesting(false)
    }

    // MARK: The top bar

    private var topBar: some View {
        Group {
            // With the island (closed Duo), the connection and controls live there instead.
            if model.arranging { ArrangeBar(model: model) } else if model.picture.island == nil { controls }
        }
        // Plain buttons: the system glass style drew overlapping grey circles here.
        .buttonStyle(.plain)
        .font(.callout)
        // One line each: on a narrow screen words shrink a little rather than wrap.
        .lineLimit(1)
        .minimumScaleFactor(0.7)
        .foregroundStyle(Color(model.look.legend))
        .padding(.horizontal, 16 + sideInset)
        .place(model.picture.bar.rect)
        .background(Color(model.look.bar).place(model.picture.bar.rect))
    }

    /// The bar: who you're connected to on the left; on the right the one button used all the
    /// time (trackpad or keys) and a menu for the rest. On the closed Duo the menu lives in
    /// the ring round the camera instead (`cameraMenu`).
    private var controls: some View {
        let status = model.connection.status
        let dot = status.isConnected ? (model.connection.paused ? model.look.paused : model.look.ok) : model.look.waiting
        let trackpad = model.picture.trackpadMode
        return HStack(spacing: 10) {
            Button { showPairing = true } label: {
                HStack(spacing: 8) {
                    Circle().fill(Color(dot)).frame(width: 8, height: 8)
                    Text(status.text).lineLimit(1)
                }
                .padding(.horizontal, 12).padding(.vertical, 7)
                .background(.white.opacity(0.06), in: Capsule())
            }
            Spacer(minLength: 8)
            // While the back trackpad borrows the camera: its live preview, always in sight.
            CameraBadge(camera: BackCamera.shared)
            Button { model.chooseTrackpad(!trackpad) } label: {
                // The word where it fits; just the icon on a narrow screen.
                ViewThatFits(in: .horizontal) {
                    Label(trackpad ? "Keys" : "Trackpad", systemImage: trackpad ? "keyboard" : "rectangle.and.hand.point.up.left")
                        .fixedSize()
                    Image(systemName: trackpad ? "keyboard" : "rectangle.and.hand.point.up.left")
                }
                .padding(.horizontal, 12).padding(.vertical, 7)
                .background(.white.opacity(trackpad ? 0.16 : 0.06), in: Capsule())
            }
            .accessibilityLabel(trackpad ? "Keys" : "Trackpad")
            .layoutPriority(1)
            if model.picture.menuButton == nil {
                menu { Image(systemName: "ellipsis").frame(width: 34, height: 30).background(.white.opacity(0.06), in: Capsule()) }
            }
        }
    }

    /// Everything else, in groups: the board, its extra rows, typing, computers, and the look.
    private func menu<L: View>(@ViewBuilder label: () -> L) -> some View {
        let face = label()
        return Menu { menuItems } label: { face }
            .menuOrder(.fixed)
    }

    /// The menu's contents: the same from the bar's "…", the camera ring and the island.
    @ViewBuilder private var menuItems: some View {
        let paused = model.connection.paused
        Section {
            Button { model.arranging = true } label: { Label("Arrange", systemImage: "slider.horizontal.3") }
            Button { model.connection.paused.toggle() } label: {
                Label(paused ? "Resume typing" : "Pause typing", systemImage: paused ? "play.fill" : "pause.fill")
            }
        }
        // Rows of buttons on or off: on puts one just above the keys (core/src/tiles.rs,
        // `with_row`); Arrange moves it elsewhere.
        Section("Extra rows") {
            ForEach(buttonRows(), id: \.self) { row in
                Toggle(isOn: Binding(
                    get: { hasRow(arrangement: model.arrangement, row: row) },
                    set: { model.arrange(withRow(arrangement: model.arrangement, row: row, on: $0)) })) {
                    Label(row.title, systemImage: row.symbol)
                }
            }
        }
        Section("Typing") {
            Toggle(isOn: Binding(get: { model.shiftToggles }, set: { model.shiftToggles = $0 })) {
                Label("Tap Shift for one capital", systemImage: "shift")
            }
            Button { showBackPad = true } label: {
                Label(model.rearTrackpad ? "Back trackpad (on)" : "Back trackpad", systemImage: "hand.point.up.left")
            }
            // One hand, held upright: which thumb the arc fans round.
            Picker(selection: Binding(
                get: { model.arrangement.leftHand },
                set: { hand in model.arrange(with: { $0.leftHand = hand }) })) {
                Text("Camera's side").tag(Bool?.none)
                Text("Left thumb").tag(Optional(true))
                Text("Right thumb").tag(Optional(false))
            } label: {
                Label("One hand", systemImage: "hand.raised")
            }
            .pickerStyle(.menu)
        }
        Section("Computer") {
            Button { showPairing = true } label: { Label("Computers", systemImage: "desktopcomputer") }
            // Turn the device into this position and it switches to the computer chosen here.
            Picker(selection: Binding(
                get: { Positions.computer(for: model.position) },
                set: { Positions.set($0, for: model.position); model.connection.useDefault($0) })) {
                Text("Don't switch").tag(String?.none)
                ForEach(Keychain.computers(), id: \.self) { Text($0).tag(Optional($0)) }
            } label: {
                Label("Computer when \(Positions.title(model.position))", systemImage: "rectangle.2.swap")
            }
            .pickerStyle(.menu)
        }
        Section("Look") {
            Toggle(isOn: $showIsland) { Label("Dynamic Island and status bar", systemImage: "capsule.portrait") }
            Picker(selection: Binding(get: { AppIcons.current }, set: { AppIcons.use($0) })) {
                ForEach(AppIcons.all, id: \.name) { Text($0.title).tag($0.name) }
            } label: {
                Label("App icon", systemImage: "app.badge")
            }
            .pickerStyle(.menu)
            if model.picture.island != nil, !model.picture.islandDocked {
                Button { model.arrange(with: { $0.islandX = nil; $0.islandY = nil }) } label: {
                    Label("Put the island back by the camera", systemImage: "arrow.uturn.backward")
                }
            }
        }
    }

    /// On the closed Duo: the island round the camera (or the plain ring, on a board without one).
    @ViewBuilder private var cameraMenu: some View {
        if let frame = model.picture.island?.rect, !model.arranging {
            island(frame)
        } else if let frame = model.picture.menuButton?.rect, !model.arranging {
            menu {
                Circle().strokeBorder(Color.white.opacity(0.25), lineWidth: 1.5)
                    .background(Circle().fill(.white.opacity(0.06)))
                    // The dots sit in the ring, beside the camera, not under it.
                    .overlay(alignment: .leading) {
                        Image(systemName: "ellipsis").font(.caption2.bold())
                            .foregroundStyle(Color(model.look.legend).opacity(0.8))
                            .padding(.leading, 3)
                    }
                    .frame(width: frame.width, height: frame.height)
            }
            .buttonStyle(.plain)
            .position(x: frame.midX, y: frame.midY)
        }
    }

    // MARK: The island

    /// The island (core/src/arrange.rs, `island`): a capsule round the camera, like the Dynamic
    /// Island, with the connection at a glance (its dot, and the computer's number in your
    /// list). Tap it to open the controls; hold it for the whole menu; drag it anywhere (it
    /// stays there, and "Put the island back" returns it to the camera).
    @ViewBuilder private func island(_ frame: CGRect) -> some View {
        let status = model.connection.status
        let dot = status.isConnected ? (model.connection.paused ? model.look.paused : model.look.ok) : model.look.waiting
        let number = model.connection.currentName.flatMap { Keychain.computers().firstIndex(of: $0) }.map { $0 + 1 }
        // Round the camera, the camera's end of the capsule stays clear: the status sits at the other end.
        let ring = model.picture.islandDocked ? model.picture.menuButton?.rect : nil
        let cameraOnRight = ring.map { $0.midX > frame.midX } ?? false
        let clearOfCamera = ring?.width ?? 0
        let capsule = Capsule().fill(.black)
            .overlay(Capsule().strokeBorder(Color(model.look.accent).opacity(islandOpen ? 0.7 : 0.25), lineWidth: 1))
        Menu { menuItems } label: {
            capsule
                .overlay {
                    HStack(spacing: 6) {
                        Circle().fill(Color(dot)).frame(width: 9, height: 9)
                        if let number { Text("\(number)").font(.caption.bold().monospacedDigit()) }
                        Image(systemName: model.picture.trackpadMode ? "rectangle.and.hand.point.up.left" : "keyboard")
                            .font(.caption)
                    }
                    .foregroundStyle(Color(model.look.legend))
                    .padding(cameraOnRight ? .trailing : .leading, clearOfCamera)
                }
                .frame(width: frame.width, height: frame.height)
                .contentShape(Capsule())
        } primaryAction: {
            withAnimation(.spring(duration: 0.3)) { islandOpen.toggle() }
        }
        .menuOrder(.fixed)
        .buttonStyle(.plain)
        .accessibilityLabel("myBoard controls: \(status.text)")
        .offset(islandDrag)
        .position(x: frame.midX, y: frame.midY)
        .simultaneousGesture(
            DragGesture(minimumDistance: 12)
                .onChanged { islandDrag = $0.translation }
                .onEnded { drag in
                    // Kept as shares of the glass, so it stays put when the screen turns.
                    let area = model.picture.area.rect
                    islandDrag = .zero
                    guard area.width > 0, area.height > 0 else { return }
                    let x = (frame.midX + drag.translation.width - area.minX) / area.width
                    let y = (frame.midY + drag.translation.height - area.minY) / area.height
                    model.arrange(with: { $0.islandX = x; $0.islandY = y })
                })
        if islandOpen { islandControls(below: frame) }
    }

    /// The island opened: the controls used most, one tap each, just under it.
    private func islandControls(below frame: CGRect) -> some View {
        let trackpad = model.picture.trackpadMode
        let area = model.picture.area.rect
        let width = min(area.width - 16, 340)
        let close = { withAnimation(.spring(duration: 0.3)) { islandOpen = false } }
        return HStack(spacing: 8) {
            Button { showPairing = true; close() } label: {
                Label(model.connection.currentName ?? "Computers", systemImage: "desktopcomputer")
                    .lineLimit(1)
            }
            Spacer(minLength: 4)
            Button { model.chooseTrackpad(!trackpad); close() } label: {
                Image(systemName: trackpad ? "keyboard" : "rectangle.and.hand.point.up.left")
            }
            .accessibilityLabel(trackpad ? "Keys" : "Trackpad")
            Button { model.arranging = true; close() } label: { Image(systemName: "slider.horizontal.3") }
                .accessibilityLabel("Arrange")
            Button { model.connection.paused.toggle(); close() } label: {
                Image(systemName: model.connection.paused ? "play.fill" : "pause.fill")
            }
            .accessibilityLabel(model.connection.paused ? "Resume typing" : "Pause typing")
        }
        .buttonStyle(.plain)
        .font(.callout)
        .foregroundStyle(Color(model.look.legend))
        .padding(.horizontal, 16).padding(.vertical, 12)
        .frame(width: width)
        .background(Capsule().fill(.black).overlay(Capsule().strokeBorder(Color(model.look.accent).opacity(0.5), lineWidth: 1)))
        // Under the island, kept on the glass.
        .position(x: min(max(frame.midX, area.minX + width / 2 + 8), area.maxX - width / 2 - 8),
                  y: frame.maxY + 34)
        .transition(.scale(scale: 0.6, anchor: .top).combined(with: .opacity))
    }

    private var localNetworkOff: some View {
        VStack(spacing: 10) {
            Image(systemName: "wifi.exclamationmark").font(.title)
            Text("myBoard needs Local Network access to find your computer. Nothing leaves your network.")
                .multilineTextAlignment(.center)
            HStack {
                Button("Open Settings") {
                    if let url = URL(string: UIApplication.openSettingsURLString) { UIApplication.shared.open(url) }
                }
                .buttonStyle(.borderedProminent)
                Button("Try again") { model.connection.retry() }.buttonStyle(.bordered)
            }
        }
        .padding(18)
        .frame(maxWidth: 380)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 16))
        .environment(\.colorScheme, .dark)
    }
}

/// One key: a well sunk into the glass (the `base` colour, shaded on its inside edge), and the
/// cap resting in it with its legend, and a lamp on Shift, Sym and Num.
private struct KeyCap: View {
    let cap: Cap
    let look: Look
    let pitch: Double

    var body: some View {
        let rim = pitch * look.gap * 0.4 // how far the well shows round the cap
        let well = RoundedRectangle(cornerRadius: pitch * look.corner + rim)
        well.fill(Color(look.base).shadow(.inner(color: .black.opacity(0.9), radius: 2, y: 1.5)))
            .overlay(well.strokeBorder(Color.white.opacity(0.06), lineWidth: 0.5)) // the lip catching light
            .place(cap.frame.rect.insetBy(dx: -rim, dy: -rim), turned: cap.angle)
        RoundedRectangle(cornerRadius: pitch * look.corner)
            .fill(Color(cap.pressed ? look.capPressed : look.cap)
                .shadow(.inner(color: .white.opacity(cap.pressed ? 0 : 0.07), radius: 0.5, y: 0.5)))
            .overlay(alignment: .topLeading) {
                if let lit = cap.lamp {
                    Circle().fill(lit ? Color(look.ok) : Color.white.opacity(0.12))
                        .frame(width: 4, height: 4)
                        .padding(pitch * 0.1)
                }
            }
            .overlay {
                Text(cap.legend)
                    .font(.system(size: pitch * (cap.isWord ? look.labelSize : look.legendSize)))
                    .foregroundStyle(Color(look.legend))
                    .minimumScaleFactor(0.5)
                    .lineLimit(1)
                    .padding(.horizontal, 3)
            }
            // A handle pair (G+H, 1+0) held together: a soft accent, so it's clear they're a combo.
            .overlay {
                if cap.accent {
                    RoundedRectangle(cornerRadius: pitch * look.corner)
                        .fill(Color(look.accent).opacity(0.18))
                        .overlay(RoundedRectangle(cornerRadius: pitch * look.corner)
                            .strokeBorder(Color(look.accent).opacity(0.7), lineWidth: 1.5))
                        .shadow(color: Color(look.accent).opacity(0.5), radius: 6)
                }
            }
            .place(cap.frame.rect, turned: cap.angle)
    }
}

// MARK: Small conversions between the core's types and SwiftUI's

extension Color {
    init(_ c: Rgba) { self.init(.sRGB, red: c.red, green: c.green, blue: c.blue, opacity: c.alpha) }
}

extension Frame {
    init(_ r: CGRect) { self.init(x: r.minX, y: r.minY, width: r.width, height: r.height) }
    var rect: CGRect { CGRect(x: x, y: y, width: width, height: height) }
}

private extension View {
    /// Sizes a view to `r` and puts it there (the core gives every frame in screen points).
    ///
    /// `position`, not `offset`: a positioned view takes up its whole container, so the board's
    /// stack is as big as the screen and nothing in it is cut off. With `offset` the stack was
    /// only as big as its largest piece (once the plate under the keys went, the trackpad
    /// area), and keys below that were clipped away.
    /// `turned` (radians, clockwise) turns it about its middle first: keys in the thumb arc.
    func place(_ r: CGRect, turned angle: Double = 0) -> some View {
        frame(width: max(0, r.width), height: max(0, r.height))
            .rotationEffect(.radians(angle))
            .position(x: r.midX, y: r.midY)
    }
}

/// The app icon's colourways (drawn by shells/icon/make-icons.py). The usual one follows
/// light and dark mode; the others are alternates, one tap in the menu.
enum AppIcons {
    /// `name` is the icon set in Assets.xcassets; `nil` is the usual one.
    static let all: [(name: String?, title: String)] = [
        (nil, "Usual (light and dark)"),
        ("AppIcon-Night", "Night: white on dark"),
        ("AppIcon-Ember", "Ember: navy on orange"),
        ("AppIcon-Navy", "Navy: orange on navy"),
        ("AppIcon-Bright", "Bright: white on orange"),
    ]

    @MainActor static var current: String? { UIApplication.shared.alternateIconName }

    @MainActor static func use(_ name: String?) {
        guard name != current, UIApplication.shared.supportsAlternateIcons else { return }
        UIApplication.shared.setAlternateIconName(name)
    }
}
