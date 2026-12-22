// MyBoardApp.swift: the app's entry point. One screen: the keyboard.
//
// How the app is put together (each file is short):
//
//   KeyboardScreen.swift  draws the board the core laid out, plus the top bar
//   TouchSurface.swift    hands every finger on the screen to the core
//   KeyboardModel.swift   holds the core's Keyboard, runs the frame tick, forwards events
//   Connection.swift      finds your computer (Bonjour) and moves bytes over the socket
//   BluetoothKeyboard.swift  Bluetooth mode: an ordinary keyboard and mouse, no app needed
//   PairSheet.swift       pair (scan the QR code or type the code) and switch computers
//   Scanner.swift         scans the computer's pairing QR code (VisionKit, on the phone)
//   Positions.swift      a computer for each way you hold it: open, closed, turned, flipped
//   Shared.swift          what the widgets share with the app: computer names, the default
//   Widgets/ (own target) the switcher and trackpad widgets
//   BackPad.swift         the back trackpad test: a practice pad, and what iOS reports
//   BackCamera.swift      the Duo's outer screen as the trackpad (iOS lends it with the camera on)
//   Device.swift          small facts about this device: posture, density, own addresses
//   Keychain.swift        keeps each computer's paired key, on this device only
//
// Every rule (layout, gestures, pairing, encryption) is in the Rust core; the Swift side only
// draws, listens to fingers and moves bytes. The core's Swift API is generated into
// Generated/myboard_ffi.swift by build-core.sh.

import SwiftUI

@main
struct MyBoardApp: App {
    /// Hands any extra screen iOS offers (the Duo's outer screen) to the back trackpad.
    @UIApplicationDelegateAdaptor(AppDelegate.self) private var appDelegate

    var body: some Scene {
        WindowGroup {
            KeyboardScreen()
                // The icon's orange for buttons, checkmarks and switches everywhere.
                .tint(Color(red: 0xE9 / 255, green: 0x45 / 255, blue: 0x2A / 255))
                // A myboard://pair link (the system camera scanned the computer's QR code):
                // open the pairing sheet filled in. Pairing still waits for a tap on Pair.
                .onOpenURL { url in
                    let model = KeyboardModel.shared
                    if let link = readPairLink(text: url.absoluteString) {
                        model.connection.offered = link
                    } else if let (name, trackpad) = Shared.readConnectLink(url) {
                        // From a widget: connect (only ever to a paired computer), maybe as trackpad.
                        model.connection.useDefault(name)
                        if trackpad { model.chooseTrackpad(true) }
                    }
                }
        }
    }
}
