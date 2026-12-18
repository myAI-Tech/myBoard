// MyBoardMacApp.swift: the myBoard menu-bar app. A keyboard icon in the menu bar; click it
// for who's connected, the pairing QR code, and settings.
//
//   MyBoardMacApp.swift  this file: the menu-bar item and its panel
//   Host.swift           runs the Rust host inside the app and keeps what it says
//
// Everything that matters (pairing, encryption, typing) happens in the Rust host
// (hosts/macos); this app only starts it and shows its notes.

import AppKit
import CoreImage.CIFilterBuiltins
import ServiceManagement
import SwiftUI

@main
struct MyBoardMacApp: App {
    @State private var host = Host()

    var body: some Scene {
        MenuBarExtra {
            Panel(host: host)
        } label: {
            Image(systemName: host.connected == nil ? "keyboard" : "keyboard.fill")
                .task { host.start() }
        }
        .menuBarExtraStyle(.window)
    }
}

/// The panel under the menu-bar icon.
private struct Panel: View {
    let host: Host
    @State private var startAtLogin = SMAppService.mainApp.status == .enabled
    @State private var confirmForget = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(host.connected.map { "Connected to \($0)" } ?? "Waiting for your phone")
                .font(.headline)
            if !host.canType { accessHint }
            if let code = host.code, let link = host.link {
                pairing(code: code, link: link)
            } else {
                Button("Pair a new phone…") { host.pairNewPhone() }
            }
            if let message = host.message {
                Text(message).font(.callout).foregroundStyle(.secondary)
            }
            if !host.running {
                Button("Start again") { host.start() }
            }
            Divider()
            Toggle("Start at login", isOn: $startAtLogin)
                .onChange(of: startAtLogin) { setStartAtLogin(startAtLogin) }
            HStack {
                Button("Forget paired phones…") { confirmForget = true }
                    .confirmationDialog("Forget every paired phone?", isPresented: $confirmForget) {
                        Button("Forget all", role: .destructive) { host.forgetPhones() }
                    } message: {
                        Text("Each phone will need to pair again with a new code.")
                    }
                Spacer()
                Button("Quit") { host.stop(); NSApp.terminate(nil) }
            }
        }
        .padding(16)
        .frame(width: 300)
    }

    /// The QR code to scan with the phone, and the code to type if you'd rather.
    private func pairing(code: String, link: String) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Scan with your phone's camera, or with myBoard's Pair sheet:").font(.callout)
            if let qr = Self.qr(link) {
                Image(nsImage: qr).interpolation(.none).resizable().frame(width: 180, height: 180)
                    .frame(maxWidth: .infinity)
            }
            Text("Or type the code: \(code)").font(.title3.monospacedDigit())
            if !host.addresses.isEmpty {
                Text("Address: " + host.addresses.joined(separator: ", ")).font(.caption).foregroundStyle(.secondary)
            }
            Button("Stop pairing") { host.stopPairing() }
        }
    }

    private var accessHint: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("myBoard can't type yet. Allow it in Privacy & Security > Accessibility.")
                .font(.callout)
            Button("Open Accessibility settings") {
                let pane = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
                if let url = URL(string: pane) { NSWorkspace.shared.open(url) }
            }
        }
    }

    private func setStartAtLogin(_ on: Bool) {
        try? on ? SMAppService.mainApp.register() : SMAppService.mainApp.unregister()
        startAtLogin = SMAppService.mainApp.status == .enabled
    }

    /// A crisp QR code image for `text` (Core Image, on this Mac).
    private static func qr(_ text: String) -> NSImage? {
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "M"
        guard let image = filter.outputImage?.transformed(by: CGAffineTransform(scaleX: 8, y: 8)),
              let cg = CIContext().createCGImage(image, from: image.extent) else { return nil }
        return NSImage(cgImage: cg, size: NSSize(width: image.extent.width, height: image.extent.height))
    }
}
