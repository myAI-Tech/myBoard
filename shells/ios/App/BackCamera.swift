// BackCamera.swift: the open Duo's outer screen as the trackpad, through the camera accessory.
//
// iOS lends an app the outer screen only while the app's camera is running and showing a live
// preview (`CameraCaptureAccessory`, iOS 27.1; Apple: "the only way to use both inner and
// outer displays at the same time"). So this mode, which you switch on yourself:
//
// - runs one camera at the lowest quality and 15 frames a second (the least work the camera
//   can do), showing a small live preview in the top bar,
// - puts a full-screen trackpad on the outer screen,
// - and turns the camera off the moment you switch the mode off or leave the app, or after
//   five minutes with no finger on the back.
//
// Privacy: the camera's picture only ever goes to the preview on screen. There is no video,
// photo or frame output anywhere in myBoard, so nothing is recorded, analysed, saved or sent.
// iOS shows its camera light the whole time. (See docs/PRIVACY.md, row 10.)

import AVFoundation
import Observation
import SwiftUI
import UIKit

@Observable
final class BackCamera {
    static let shared = BackCamera()

    /// The person switched the mode on.
    private(set) var isOn = false
    /// iOS is showing our trackpad on the outer screen right now.
    var outerScreenShown = false
    /// Why the mode couldn't start, if it couldn't.
    private(set) var problem: String?

    /// The capture session: one camera input, and nothing taking frames out of it.
    @ObservationIgnored let session = AVCaptureSession()
    @ObservationIgnored private let queue = DispatchQueue(label: "myboard.camera")
    /// The last touch on the back, and the timer that turns the camera off when it's old.
    @ObservationIgnored private var lastTouch = Date()
    @ObservationIgnored private var idleTimer: Timer?
    /// No finger on the back for this long turns the camera off, to save battery.
    static let idleLimit: TimeInterval = 5 * 60

    private init() {}

    /// Asks for the camera (once), then starts it.
    func turnOn() {
        problem = nil
        AVCaptureDevice.requestAccess(for: .video) { granted in
            DispatchQueue.main.async {
                guard granted else {
                    self.problem = "Camera access is off. The outer screen is only lent to apps with the camera on: Settings > myBoard > Camera."
                    return
                }
                self.isOn = true
                self.touched()
                self.idleTimer?.invalidate()
                self.idleTimer = Timer.scheduledTimer(withTimeInterval: 30, repeats: true) { [weak self] _ in
                    guard let self, Date().timeIntervalSince(self.lastTouch) > Self.idleLimit else { return }
                    self.turnOff()
                }
                self.queue.async { self.start() }
            }
        }
    }

    /// A finger on the back: the camera stays on a while longer.
    func touched() { lastTouch = Date() }

    func turnOff() {
        idleTimer?.invalidate()
        idleTimer = nil
        isOn = false
        outerScreenShown = false
        queue.async { if self.session.isRunning { self.session.stopRunning() } }
    }

    /// Runs on `queue`: startRunning blocks while the camera spins up.
    private func start() {
        if session.inputs.isEmpty {
            session.beginConfiguration()
            session.sessionPreset = .low // only a thumbnail is shown: save power
            if let camera = Self.camera(), let input = try? AVCaptureDeviceInput(device: camera), session.canAddInput(input) {
                session.addInput(input)
            }
            session.commitConfiguration()
            if let camera = (session.inputs.first as? AVCaptureDeviceInput)?.device { Self.slowDown(camera) }
        }
        guard !session.inputs.isEmpty else {
            DispatchQueue.main.async { self.problem = "No camera available."; self.isOn = false }
            return
        }
        session.startRunning()
    }

    /// 15 frames a second, if the camera can go that slow: about half the work of 30.
    private static func slowDown(_ camera: AVCaptureDevice) {
        let fifteen = CMTime(value: 1, timescale: 15)
        let canDo = camera.activeFormat.videoSupportedFrameRateRanges.contains { $0.minFrameRate <= 15 }
        guard canDo, (try? camera.lockForConfiguration()) != nil else { return }
        camera.activeVideoMinFrameDuration = fifteen
        camera.activeVideoMaxFrameDuration = fifteen
        camera.unlockForConfiguration()
    }

    /// The outer ultra-wide camera if there is one, else any camera.
    private static func camera() -> AVCaptureDevice? {
        let outer = AVCaptureDevice.DiscoverySession(deviceTypes: [.builtInOuterUltraWideCamera],
                                                     mediaType: .video, position: .unspecified).devices.first
        return outer ?? AVCaptureDevice.default(for: .video)
    }
}

/// The live preview: a view whose layer shows the session's picture, and nothing else.
struct CameraThumbnail: UIViewRepresentable {
    let session: AVCaptureSession

    final class PreviewView: UIView {
        override class var layerClass: AnyClass { AVCaptureVideoPreviewLayer.self }
    }

    func makeUIView(context: Context) -> PreviewView {
        let v = PreviewView()
        let layer = v.layer as? AVCaptureVideoPreviewLayer
        layer?.session = session
        layer?.videoGravity = .resizeAspectFill
        return v
    }

    func updateUIView(_ v: PreviewView, context: Context) {}
}

/// What iOS shows on the outer screen: all trackpad, with a dim hint.
struct OuterTrackpad: View {
    private let model = KeyboardModel.shared

    var body: some View {
        GeometryReader { proxy in
            ZStack {
                Color.black
                Text("myBoard trackpad").font(.caption).foregroundStyle(.white.opacity(0.25))
                TouchSurface(rear: model)
            }
            .onAppear { model.startBackPad(.outerScreen("camera accessory"), size: proxy.size) }
            .onDisappear { model.stopBackPad() }
        }
        .ignoresSafeArea()
    }
}

/// While the camera mode is on: the live thumbnail (shown in the top bar), with the
/// outer-screen trackpad attached to it as the camera's accessory (iOS wants the accessory on
/// the camera's own view).
struct CameraBadge: View {
    let camera: BackCamera

    var body: some View {
        if camera.isOn {
            CameraThumbnail(session: camera.session)
                .frame(width: 56, height: 32)
                .clipShape(RoundedRectangle(cornerRadius: 6))
                .sceneAccessory {
                    // A binding: iOS may switch the accessory off itself, and then the
                    // camera goes off too.
                    CameraCaptureAccessory(isEnabled: Binding(
                        get: { camera.isOn },
                        set: { if !$0 { camera.turnOff() } }
                    )) {
                        OuterTrackpad()
                    }
                    .onAvailabilityChange { camera.outerScreenShown = $0 }
                }
        }
    }
}
