// BackPad.swift: the back trackpad, on the open Duo's outer screen or as a practice pad.
//
// The core already understands back-screen gestures (core/src/rearpad.rs: point, tap, scroll,
// swipes, two-handed spreads). What isn't known yet is how iOS hands an app the outer screen
// while the Duo is open (docs/REAR_TRACKPAD.md, "What has to wait for the apps"). So:
//
// - `AppDelegate` takes any extra screen iOS offers (any scene that isn't the main app window)
//   and turns it into a back trackpad.
// - `BackPadTest` is a full-screen practice pad on the front: the same gestures, not mirrored,
//   so they can be tried today. It also shows what iOS reports about screens and scenes, which
//   tells us how to reach the outer screen.

import SwiftUI
import UIKit

// MARK: Taking the outer screen, if iOS offers it

final class AppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, configurationForConnecting session: UISceneSession,
                     options: UIScene.ConnectionOptions) -> UISceneConfiguration {
        let config = UISceneConfiguration(name: nil, sessionRole: session.role)
        // The main window stays SwiftUI's; any other screen becomes the back trackpad.
        if session.role != .windowApplication {
            config.delegateClass = OuterScreenDelegate.self
        }
        return config
    }
}

/// Puts a back trackpad on an extra screen.
final class OuterScreenDelegate: NSObject, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let windowScene = scene as? UIWindowScene else { return }
        let w = UIWindow(windowScene: windowScene)
        w.rootViewController = UIHostingController(rootView: OuterScreenPad(role: session.role.rawValue))
        w.makeKeyAndVisible()
        window = w
    }

    func sceneDidDisconnect(_ scene: UIScene) {
        KeyboardModel.shared.stopBackPad()
        window = nil
    }
}

/// The outer screen: all trackpad, nothing to look at but a dim hint.
private struct OuterScreenPad: View {
    let role: String
    private let model = KeyboardModel.shared

    var body: some View {
        GeometryReader { proxy in
            ZStack {
                Color.black
                Text("myBoard trackpad").font(.caption).foregroundStyle(.white.opacity(0.25))
                TouchSurface(rear: model)
            }
            .onAppear { model.startBackPad(.outerScreen(role), size: proxy.size) }
        }
        .ignoresSafeArea()
    }
}

// MARK: The practice pad and what iOS reports

struct BackPadTest: View {
    let model: KeyboardModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .topLeading) {
                Color(model.look.background)
                RoundedRectangle(cornerRadius: 18)
                    .fill(Color.white.opacity(model.backFingers > 0 ? 0.08 : 0.04))
                    .padding(12)
                VStack(alignment: .leading, spacing: 8) {
                    HStack {
                        Text("Back trackpad test").font(.headline)
                        Spacer()
                        Button("Done") { dismiss() }.buttonStyle(.borderedProminent)
                    }
                    Text("Fingers: \(model.backFingers)").monospacedDigit()
                    outerScreenSwitch
                    Text(Self.cheatSheet).font(.caption).foregroundStyle(.secondary)
                    Text(Self.report()).font(.caption.monospaced()).foregroundStyle(.secondary)
                }
                .padding(24)
                TouchSurface(rear: model)
                    .padding(.top, 250)
            }
            .foregroundStyle(Color(model.look.legend))
            .onAppear {
                // Only the area below the notes counts as the pad.
                let pad = CGSize(width: proxy.size.width, height: max(0, proxy.size.height - 250))
                if model.backPad == .off { model.startBackPad(.practice, size: pad) }
            }
            .onDisappear { if model.backPad == .practice { model.stopBackPad() } }
        }
        .ignoresSafeArea()
    }

    /// The real back screen: iOS lends it only while the camera runs, so say so plainly.
    private var outerScreenSwitch: some View {
        let camera = BackCamera.shared
        return VStack(alignment: .leading, spacing: 4) {
            Toggle("Use the outer screen (turns the camera on)", isOn: Binding(
                get: { camera.isOn },
                set: { $0 ? camera.turnOn() : camera.turnOff() }))
            Text("iOS only lends apps the outer screen while their camera is running. myBoard shows a small live preview in the top bar and records, saves and sends nothing.")
                .font(.caption2).foregroundStyle(.secondary)
            if let problem = camera.problem { Text(problem).font(.caption2).foregroundStyle(.orange) }
        }
        .frame(maxWidth: 520)
    }

    private static let cheatSheet = """
        1 finger: move · tap: click · tap then drag: hold and drag
        2 fingers: scroll · tap: right click   3 fingers: tap middle click, swipe
        2+2 or 3+3 (both hands) apart or together: switch layer or hotkey (style/gestures.toml)
        """

    /// What iOS says about screens and scenes right now. Read this out on the open Duo: it
    /// shows whether the outer screen is offered to apps, and how.
    static func report() -> String {
        let screens = UIScreen.screens.map { "\(Int($0.bounds.width))x\(Int($0.bounds.height))" }
        let scenes = UIApplication.shared.connectedScenes.map { scene in
            "\(scene.session.role.rawValue) (\(String(describing: scene.activationState)))"
        }
        let pad: String = switch KeyboardModel.shared.backPad {
        case .off: "off"
        case .practice: "practice pad"
        case .outerScreen(let role): "outer screen (\(role))"
        }
        return "Screens: \(screens.joined(separator: ", "))\nScenes: \(scenes.joined(separator: "; "))\nBack trackpad: \(pad)"
    }
}
