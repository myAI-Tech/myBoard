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
    /// The closed Duo's island, grown into its controls (a tap grows it; a tap elsewhere shrinks it).
    @State private var islandOpen = false
    /// The control centre (ControlCenter.swift) is open.
    @State private var showControls = false
    /// The one-handed grip is being dragged: the arrangement and board when it began.
    @State private var gripFrom: (Arrangement, CGRect)?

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
                    ArrangeOutline(model: model, handles: true)
                    ArrangeSurface(model: model)
                    ArrangeSpots(model: model)
                } else {
                    // Outlined while G+H or 1+0 are held as handles (handles.rs).
                    if model.picture.handles { ArrangeOutline(model: model) }
                    TouchSurface(model: model)
                }
                topBar
                if !model.arranging { oneHandGrip }
                cameraMenu
                if showControls {
                    ControlCenter(model: model, showPairing: $showPairing, showBackPad: $showBackPad,
                                  showIsland: $showIsland, close: closeControls)
                }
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
            // In the Hex style they're hexagons in honeycomb clusters, like the keys.
            ForEach(Array(pic.tiles.flatMap(\.buttons).enumerated()), id: \.offset) { _, b in
                let shape = CapShape(hex: pic.hex, radius: pitch * look.corner)
                shape.fill(Color.white.opacity(0.05))
                    .overlay(shape.stroke(Color.white.opacity(0.1), lineWidth: 0.5))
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
                    .place(pic.hex ? Hexagon.around(b.frame.rect.insetBy(dx: 1.5, dy: 1.5)) : b.frame.rect)
            }
            // Each key in its well.
            ForEach(Array(pic.caps.enumerated()), id: \.offset) { _, cap in
                KeyCap(cap: cap, look: look, pitch: pitch, hex: pic.hex)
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
            // The bubbles (core/src/bubbles.rs), like AssistiveTouch: a dark glass disc with a
            // soft ring, the finger count or the modifiers' symbols on it, lit while locked.
            ForEach(Array(pic.bubbles.enumerated()), id: \.offset) { _, b in
                Circle().fill(b.lit ? Color(look.accent) : Color.black.opacity(0.55))
                    .overlay(Circle().strokeBorder(.white.opacity(0.35), lineWidth: 1.5))
                    .overlay {
                        VStack(spacing: 0) {
                            if b.fingers { Image(systemName: "hand.raised.fingers.spread").font(.system(size: pitch * 0.22)) }
                            Text(b.label).font(.system(size: pitch * (b.fingers ? 0.26 : 0.32), weight: .semibold))
                        }
                        .foregroundStyle(b.lit ? .black : .white)
                    }
                    .shadow(color: .black.opacity(0.4), radius: 6, y: 2)
                    .place(b.frame.rect)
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
        .padding(.horizontal, 16 + (model.picture.bar.height < 1 ? 0 : sideInset))
        .background {
            if model.picture.bar.height < 1, model.arranging {
                Capsule().fill(.ultraThinMaterial).environment(\.colorScheme, .dark)
            }
        }
        .place(barFrame)
        .background(Color(model.look.bar).place(model.picture.bar.rect))
    }

    /// Where the bar's contents go: the bar, or on a board without one (the closed Duo) the
    /// Arrange bar floats as a pill at the top of the glass while arranging.
    private var barFrame: CGRect {
        let bar = model.picture.bar.rect
        guard bar.height < 1, model.arranging else { return bar }
        let area = model.picture.area.rect
        // Along the top, beside the camera's column, not under it.
        let room = model.picture.besideCamera(CGRect(x: area.minX + 12, y: area.minY + 8, width: area.width - 24, height: 48))
        let width = min(room.width, 520)
        return CGRect(x: room.midX - width / 2, y: room.minY, width: width, height: 48)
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
                Button(action: openControls) {
                    Image(systemName: "ellipsis").frame(width: 34, height: 30).background(.white.opacity(0.06), in: Capsule())
                }
                .accessibilityLabel("Controls")
            }
        }
    }

    /// Everything else lives in the control centre (ControlCenter.swift): this opens it.
    private func openControls() {
        islandOpen = false
        withAnimation(.spring(duration: 0.3)) { showControls = true }
    }

    private func closeControls() {
        withAnimation(.spring(duration: 0.25)) { showControls = false }
    }

    /// On the closed Duo: the island round the camera (or the plain ring, on a board without one).
    @ViewBuilder private var cameraMenu: some View {
        if let frame = model.picture.island?.rect, !model.arranging {
            island(frame)
        } else if let frame = model.picture.menuButton?.rect, !model.arranging {
            Button(action: openControls) {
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
            .accessibilityLabel("Controls")
            .position(x: frame.midX, y: frame.midY)
        }
    }

    // MARK: The one-handed grip

    /// Held in one hand, G+H and 1+0 need two fingers. So the one-thumb sweep has a grip at
    /// its top corner by the thumb: drag it up or down for taller or shorter keys, away from
    /// the thumb to reach further across (bigger keys) or back for a shorter, easier reach.
    @ViewBuilder private var oneHandGrip: some View {
        let pic = model.picture
        let area = pic.area.rect
        // The sweep: upright, and the keys bent round a thumb.
        if area.height > area.width, pic.caps.contains(where: { $0.angle != 0 }) {
            let board = pic.board.rect
            let leftThumb = model.arrangement.leftHand ?? (pic.menuButton.map { $0.rect.midX < area.midX } ?? false)
            let at = CGPoint(x: leftThumb ? board.minX + 22 : board.maxX - 22, y: max(area.minY + 14, board.minY - 16))
            Capsule().fill(.white.opacity(0.22))
                .overlay(Image(systemName: "arrow.up.left.and.arrow.down.right").font(.system(size: 11, weight: .bold))
                    .foregroundStyle(.white.opacity(0.8)))
                .frame(width: 44, height: 24)
                .contentShape(Rectangle().inset(by: -10))
                .position(at)
                .gesture(
                    DragGesture(minimumDistance: 2)
                        .onChanged { drag in
                            if gripFrom == nil { gripFrom = (model.arrangement, board) }
                            guard let (from, b) = gripFrom else { return }
                            // Away from the thumb is "wider" (reach), up is "taller".
                            let side: CGFloat = leftThumb ? 1 : -1
                            model.arrange(ArrangeSurface.Arranger.pulled((x: side, y: -1, from: from, board: b),
                                                                          by: CGPoint(x: drag.translation.width, y: drag.translation.height),
                                                                          area: area))
                        }
                        .onEnded { _ in gripFrom = nil })
                .accessibilityLabel("Resize the keys")
        }
    }

    // MARK: The island

    /// The island (core/src/arrange.rs, `island`): a black pill round the camera, drawn like
    /// the iOS Dynamic Island's compact look: a glyph at each end, the camera between them.
    /// The leading glyph is the computer, tinted by the connection (green connected, amber
    /// paused, grey looking) with its number in your list; the trailing one is Keys or
    /// Trackpad. It stays by the camera (only the stick and the bubbles move). Tap: it grows,
    /// as the Dynamic Island does, into the controls used most. Hold: the control centre.
    @ViewBuilder private func island(_ frame: CGRect) -> some View {
        let status = model.connection.status
        let tint = status.isConnected ? (model.connection.paused ? model.look.paused : model.look.ok) : model.look.waiting
        let number = model.connection.currentName.flatMap { Keychain.computers().firstIndex(of: $0) }.map { $0 + 1 }
        // The camera's end of the pill stays clear; the glyphs sit either side of it.
        let ring = model.picture.menuButton?.rect
        let cameraOnRight = ring.map { $0.midX > frame.midX } ?? false
        let clearOfCamera = ring?.width ?? 0
        let glyph = Font.system(size: frame.height * 0.36, weight: .semibold)
        Group {
            if islandOpen {
                islandExpanded(from: frame, cameraOnRight: cameraOnRight)
            } else if frame.width < frame.height * 1.5 {
                // Condensed (sideways, in the camera's column): just a ring round the camera,
                // tinted by the connection. Tap and hold as for the pill.
                Circle().strokeBorder(Color(tint), lineWidth: 2.5)
                    .background(Circle().fill(.black))
                    .frame(width: frame.width, height: frame.height)
                    .contentShape(Circle())
                    .onTapGesture { withAnimation(.spring(duration: 0.35, bounce: 0.25)) { islandOpen = true } }
                    .onLongPressGesture(minimumDuration: 0.4) { openControls() }
                    .accessibilityAddTraits(.isButton)
                    .accessibilityAction(named: "Controls") { openControls() }
                    .accessibilityLabel("myBoard: \(status.text)")
                    .position(x: frame.midX, y: frame.midY)
            } else {
                Capsule().fill(.black)
                    .overlay {
                        HStack(spacing: 4) {
                            HStack(spacing: 3) {
                                Image(systemName: "laptopcomputer").foregroundStyle(Color(tint))
                                if let number { Text("\(number)").monospacedDigit() }
                            }
                            Spacer(minLength: 0)
                            Image(systemName: model.picture.trackpadMode ? "rectangle.and.hand.point.up.left.fill" : "keyboard.fill")
                        }
                        .font(glyph)
                        .foregroundStyle(.white)
                        .padding(.horizontal, frame.height * 0.32)
                        .padding(cameraOnRight ? .trailing : .leading, clearOfCamera)
                    }
                    .frame(width: frame.width, height: frame.height)
                    .contentShape(Capsule())
                    .onTapGesture { withAnimation(.spring(duration: 0.35, bounce: 0.25)) { islandOpen = true } }
                    .onLongPressGesture(minimumDuration: 0.4) { openControls() }
                    .accessibilityAddTraits(.isButton)
                    .accessibilityAction(named: "Controls") { openControls() }
                    .accessibilityLabel("myBoard: \(status.text)")
                    .position(x: frame.midX, y: frame.midY)
            }
        }
        .sensoryFeedback(.impact(weight: .light), trigger: showControls)
    }

    /// The island grown, as the Dynamic Island does: from the camera's corner into a rounded
    /// card with the controls used most, under the camera's row. Tap the computer to switch,
    /// "…" for the control centre, or anywhere else on the glass to shrink it back.
    private func islandExpanded(from frame: CGRect, cameraOnRight: Bool) -> some View {
        let trackpad = model.picture.trackpadMode
        let area = model.picture.area.rect
        let close = { withAnimation(.spring(duration: 0.3)) { islandOpen = false } }
        // Beside the camera's column (iOS draws the clock and battery there), on the glass,
        // from the island's top down, or (a camera low down) from its bottom up.
        let room = model.picture.besideCamera(CGRect(x: area.minX + 8, y: frame.minY, width: area.width - 16, height: frame.height))
        let width = min(room.width, 360)
        let x = cameraOnRight ? room.maxX - width : room.minX
        let low = frame.midY > area.midY
        let height: CGFloat = 14 + 22 + 12 + 44 + 14
        let y = low ? min(frame.maxY, area.maxY - 8) - height : max(frame.minY, area.minY)
        return ZStack(alignment: .topLeading) {
            // Anywhere else on the glass shrinks it back.
            Color.clear.contentShape(Rectangle()).onTapGesture(perform: close)
            let buttons = HStack(spacing: 10) {
                islandButton("laptopcomputer", "Computers", false) { showPairing = true; close() }
                islandButton(trackpad ? "keyboard" : "rectangle.and.hand.point.up.left", trackpad ? "Keys" : "Trackpad", trackpad) {
                    model.chooseTrackpad(!trackpad); close()
                }
                islandButton("slider.horizontal.3", "Arrange", false) { model.arranging = true; close() }
                islandButton(model.connection.paused ? "play.fill" : "pause.fill",
                             model.connection.paused ? "Resume typing" : "Pause typing", model.connection.paused) {
                    model.connection.paused.toggle()
                }
                Spacer(minLength: 0)
                islandButton("ellipsis", "Controls", false) { openControls() }
            }
            // The connection on the side nearest the camera's row.
            VStack(alignment: .leading, spacing: 12) {
                if low { buttons; connectionLine } else { connectionLine; buttons }
            }
            .buttonStyle(.plain)
            .foregroundStyle(.white)
            .padding(14)
            .frame(width: width, height: height, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: 30, style: .continuous).fill(.black))
            .offset(x: x, y: y)
            .transition(.scale(scale: 0.4, anchor: low ? (cameraOnRight ? .bottomTrailing : .bottomLeading)
                                                       : (cameraOnRight ? .topTrailing : .topLeading))
                .combined(with: .opacity))
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    /// One round button in the grown island, lit with the accent when on.
    private func islandButton(_ symbol: String, _ label: String, _ on: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 17, weight: .semibold))
                .frame(width: 44, height: 44)
                .background(Circle().fill(on ? Color(model.look.accent) : .white.opacity(0.14)))
                .foregroundStyle(on ? .black : .white)
        }
        .accessibilityLabel(label)
    }

    /// The connection in words, for the grown island.
    private var connectionLine: some View {
        let s = model.connection.status
        let tint = s.isConnected ? (model.connection.paused ? model.look.paused : model.look.ok) : model.look.waiting
        return HStack(spacing: 6) {
            Circle().fill(Color(tint)).frame(width: 8, height: 8)
            Text(s.text).font(.callout).lineLimit(1).minimumScaleFactor(0.7)
        }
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
/// In the Hex style the well and cap are hexagons round the key's frame (`Hexagon.around`).
private struct KeyCap: View {
    let cap: Cap
    let look: Look
    let pitch: Double
    var hex = false

    var body: some View {
        let rim = pitch * look.gap * 0.4 // how far the well shows round the cap
        let frame = hex ? Hexagon.around(cap.frame.rect) : cap.frame.rect
        let well = CapShape(hex: hex, radius: pitch * look.corner + rim)
        well.fill(Color(look.base).shadow(.inner(color: .black.opacity(0.9), radius: 2, y: 1.5)))
            .overlay(well.stroke(Color.white.opacity(0.06), lineWidth: 0.5)) // the lip catching light
            .place(frame.insetBy(dx: -rim, dy: -rim), turned: cap.angle)
        CapShape(hex: hex, radius: pitch * look.corner)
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
            // A hold key (core/src/holds.rs): a small coloured corner, top right (a dot by the
            // top-right edge on a hexagon, which has no corner there).
            .overlay(alignment: .topTrailing) {
                if let hold = cap.hold {
                    if hex {
                        Circle().fill(hold.color).frame(width: 5, height: 5)
                            .padding(.top, frame.height * 0.3).padding(.trailing, frame.width * 0.14)
                    } else {
                        HoldCorner(radius: pitch * look.corner, arm: pitch * 0.16)
                            .stroke(hold.color, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                            .padding(1.5)
                    }
                }
            }
            // A handle pair (G+H, 1+0) held together: a soft accent, so it's clear they're a combo.
            .overlay {
                if cap.accent {
                    CapShape(hex: hex, radius: pitch * look.corner)
                        .fill(Color(look.accent).opacity(0.18))
                        .overlay(CapShape(hex: hex, radius: pitch * look.corner)
                            .stroke(Color(look.accent).opacity(0.7), lineWidth: 1.5))
                        .shadow(color: Color(look.accent).opacity(0.5), radius: 6)
                }
            }
            .place(frame, turned: cap.angle)
    }
}

/// A key's or button's outline: rounded as the theme has it, or a hexagon in the Hex style.
struct CapShape: Shape {
    let hex: Bool
    let radius: CGFloat

    func path(in r: CGRect) -> Path {
        hex ? Hexagon().path(in: r) : RoundedRectangle(cornerRadius: radius).path(in: r)
    }
}

/// A hexagon with a point at the top and bottom, filling its rectangle. Wider than a regular
/// hexagon (the space bar), it stretches: flat along the top and bottom between the points'
/// slopes.
///
/// The core gives each hex key only the part of its hexagon that's its alone, a row tall
/// (`Layout.hex` in core/src/layout.rs); `around` is the whole hexagon round that part, its
/// points reaching a sixth of the part's height above and below.
struct Hexagon: Shape {
    func path(in r: CGRect) -> Path {
        // How far each sloping edge runs across: half a regular hexagon's width at this height.
        let slope = min(r.width / 2, r.height * sqrt(3) / 4)
        let (q1, q3) = (r.minY + r.height / 4, r.minY + r.height * 3 / 4)
        var p = Path()
        p.move(to: CGPoint(x: r.minX, y: q1))
        p.addLine(to: CGPoint(x: r.minX + slope, y: r.minY))
        p.addLine(to: CGPoint(x: r.maxX - slope, y: r.minY))
        p.addLine(to: CGPoint(x: r.maxX, y: q1))
        p.addLine(to: CGPoint(x: r.maxX, y: q3))
        p.addLine(to: CGPoint(x: r.maxX - slope, y: r.maxY))
        p.addLine(to: CGPoint(x: r.minX + slope, y: r.maxY))
        p.addLine(to: CGPoint(x: r.minX, y: q3))
        p.closeSubpath()
        return p
    }

    /// The whole hexagon round a hex key's or button's own part.
    static func around(_ part: CGRect) -> CGRect {
        part.insetBy(dx: 0, dy: -part.height / 6)
    }
}

extension Picture {
    /// `r` cut back to stop short of the camera's column, where it runs into it: on the closed
    /// Duo iOS draws the clock, battery and Wi-Fi there, over the app (`keepClear`, from the
    /// core). `r` as it is elsewhere.
    func besideCamera(_ r: CGRect) -> CGRect {
        guard let ring = menuButton?.rect, let clear = keepClear?.rect else { return r }
        let column = CGRect(x: ring.minX - 8, y: clear.minY, width: ring.width + 16, height: clear.height)
        guard r.intersects(column) else { return r }
        if ring.midX > r.midX {
            return CGRect(x: r.minX, y: r.minY, width: max(0, column.minX - r.minX), height: r.height)
        }
        return CGRect(x: column.maxX, y: r.minY, width: max(0, r.maxX - column.maxX), height: r.height)
    }
}

/// The top-right corner of a key's cap, following its rounding, with a short arm along each
/// edge: the mark on a hold key.
struct HoldCorner: Shape {
    let radius: CGFloat
    let arm: CGFloat

    func path(in r: CGRect) -> Path {
        let radius = min(radius, r.width / 2, r.height / 2)
        var p = Path()
        p.move(to: CGPoint(x: r.maxX - radius - arm, y: r.minY))
        p.addLine(to: CGPoint(x: r.maxX - radius, y: r.minY))
        p.addArc(center: CGPoint(x: r.maxX - radius, y: r.minY + radius), radius: radius,
                 startAngle: .degrees(-90), endAngle: .degrees(0), clockwise: false)
        p.addLine(to: CGPoint(x: r.maxX, y: r.minY + radius + arm))
        return p
    }
}

extension HoldColour {
    /// The corner's colour: grey for the handles, yellow for the computer's own, blue for yours.
    var color: Color {
        switch self {
        case .handle: .white.opacity(0.45)
        case .system: Color(red: 1, green: 0.78, blue: 0.2)
        case .yours: Color(red: 0.35, green: 0.62, blue: 1)
        }
    }

    /// What the colour means, for the legend.
    var meaning: String {
        switch self {
        case .handle: "Hold two together to move and size the keys"
        case .system: "The computer's own"
        case .yours: "Yours to set"
        }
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

extension View {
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
