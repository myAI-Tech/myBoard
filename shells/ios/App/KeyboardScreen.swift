// KeyboardScreen.swift: the one screen. Draws the board the core laid out, the top bar, and
// lays the touch surface over it all.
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
                board
                TouchSurface(model: model)
                topBar
            }
            // Lay out again whenever the screen (size, rotation, hinge) or posture changes.
            .onChange(of: screen, initial: true) { model.update(screen: screen, posture: posture) }
            .onChange(of: posture) { model.update(screen: screen, posture: posture) }
        }
        .ignoresSafeArea()
        .statusBarHidden()
        .onHingeChange { _, context in isClosedDuo = context.hinge?.status == .closed }
        .onAppear { model.start() }
        .onDisappear { model.stop() }
        // Leaving the app turns the camera off; coming back doesn't turn it on by itself.
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)) { _ in
            BackCamera.shared.turnOff()
        }
        .sheet(isPresented: $showPairing) { PairSheet(connection: model.connection) }
        .fullScreenCover(isPresented: $showBackPad) { BackPadTest(model: model) }
        .overlay { if model.connection.status == .localNetworkDenied { localNetworkOff } }
    }

    // MARK: The board

    private var board: some View {
        let pic = model.picture
        let look = model.look
        let pitch = pic.pitch
        return ZStack(alignment: .topLeading) {
            // The trackpad areas, brighter while the surface is a trackpad.
            ForEach(Array(pic.trackpad.enumerated()), id: \.offset) { _, area in
                RoundedRectangle(cornerRadius: 14)
                    .fill(Color.white.opacity(pic.trackpadMode ? 0.07 : 0.025))
                    .place(area.rect.insetBy(dx: 8, dy: 8))
            }
            // The base under the keys, then each cap.
            RoundedRectangle(cornerRadius: pitch * 0.18)
                .fill(Color(look.base))
                .place(pic.board.rect.insetBy(dx: -pitch * 0.12, dy: -pitch * 0.12))
            ForEach(Array(pic.caps.enumerated()), id: \.offset) { _, cap in
                KeyCap(cap: cap, look: look, pitch: pitch)
            }
            .opacity(pic.trackpadMode ? look.dimmedLayer : 1)
            .animation(.easeOut(duration: 0.15), value: pic.trackpadMode)
        }
        .allowsHitTesting(false)
    }

    // MARK: The top bar

    private var topBar: some View {
        let status = model.connection.status
        let dot = status.isConnected ? (model.connection.paused ? model.look.paused : model.look.ok) : model.look.waiting
        return HStack(spacing: 12) {
            Button { showPairing = true } label: {
                HStack(spacing: 8) {
                    Circle().fill(Color(dot)).frame(width: 9, height: 9)
                    Text(status.text).lineLimit(1)
                }
            }
            Spacer()
            // While the back trackpad borrows the camera: its live preview, always in sight.
            CameraBadge(camera: BackCamera.shared)
            // The back trackpad: in use on the outer screen, or try it on a practice pad.
            Button(model.rearTrackpad ? "Back trackpad on" : "Back trackpad") { showBackPad = true }
            Button(model.picture.trackpadMode ? "Keys" : "Trackpad") { model.chooseTrackpad(!model.picture.trackpadMode) }
            Button(model.connection.paused ? "Resume" : "Pause") { model.connection.paused.toggle() }
        }
        // Plain buttons: the system glass style drew overlapping grey circles here.
        .buttonStyle(.plain)
        .font(.callout)
        .foregroundStyle(Color(model.look.legend))
        .padding(.horizontal, 16 + max(Self.sideInsets.left, Self.sideInsets.right))
        .place(model.picture.bar.rect)
        .background(Color(model.look.bar).place(model.picture.bar.rect))
    }

    /// The window's left and right safe-area insets (rounded corners, the camera): the bar's
    /// buttons keep out of them; the keys only avoid the real cutout.
    private static var sideInsets: UIEdgeInsets {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.first?.keyWindow?.safeAreaInsets ?? .zero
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

/// One key cap: a rounded rectangle with its legend, and a lamp on Shift, Sym and Num.
private struct KeyCap: View {
    let cap: Cap
    let look: Look
    let pitch: Double

    var body: some View {
        RoundedRectangle(cornerRadius: pitch * look.corner)
            .fill(Color(cap.pressed ? look.capPressed : look.cap))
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
            .place(cap.frame.rect)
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
    /// Sizes a view to `r` and moves it there (the core gives every frame in screen points).
    func place(_ r: CGRect) -> some View {
        frame(width: max(0, r.width), height: max(0, r.height)).offset(x: r.minX, y: r.minY)
    }
}
