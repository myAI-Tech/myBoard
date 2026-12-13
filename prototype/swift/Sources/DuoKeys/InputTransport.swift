// InputTransport.swift: how Duo Keys' events leave the phone, whatever carries them.
//
// The screen and the reducer only ever call `send`. Two carriers:
// - `NetworkTransport`: Bonjour + paired, encrypted TCP to the DuoKeys helper app on a Mac
//   (works today).
// - `BLEBridgeTransport`: Bluetooth LE to a small USB dongle that shows up on any computer as an
//   ordinary USB keyboard and mouse, so the computer needs no software at all (Mac, Windows,
//   Linux). The dongle's protocol is specified in Docs/DUOKEYS_BRIDGE.md; this class is a stub
//   until its firmware exists.
//
// Why not Bluetooth straight to the computer? iOS doesn't let apps present themselves as a
// Bluetooth keyboard or mouse (Core Bluetooth won't advertise the HID service), so something on
// the other end has to translate: a helper app or a dongle.
//
// Layer: Shell (protocol). Map: Docs/ENGINE.md.
// Key types: InputTransport, BLEBridgeTransport, TransportKind.

import Foundation
import Observation

/// Anything that can carry input events to a computer.
protocol InputTransport: AnyObject {
    /// One line for the top bar ("Connected to …", "Looking for your Mac…").
    var statusText: String { get }
    var isConnected: Bool { get }
    func start()
    func stop()
    /// Sends one event if connected; dropped otherwise.
    func send(_ e: InputEvent)
}

/// Which carrier the user picked (Duo Keys settings).
enum TransportKind: String, CaseIterable, Identifiable {
    case network, bleBridge
    var id: String { rawValue }
    var title: String {
        switch self {
        case .network: "Mac helper app (Wi-Fi)"
        case .bleBridge: "USB bridge (Bluetooth), coming"
        }
    }
}

extension NetworkTransport {
    var statusText: String { status.text }
    var isConnected: Bool { status.isConnected }
}

/// Bluetooth LE to the USB bridge dongle. A stub: it reports that the bridge isn't available
/// yet and drops events. `BridgeReport` (Docs/DUOKEYS_BRIDGE.md) is the format it will write.
@Observable
final class BLEBridgeTransport: InputTransport {
    private(set) var statusText = "USB bridge: not built yet"
    var isConnected: Bool { false }
    func start() {}
    func stop() {}
    func send(_ e: InputEvent) { _ = BridgeReport.encode(e) }
}

/// The bridge's compact report format (see Docs/DUOKEYS_BRIDGE.md): a 1-byte type and fixed
/// little-endian fields, small enough for one BLE write without response.
enum BridgeReport {
    static func encode(_ e: InputEvent) -> Data {
        var d = Data()
        func i16(_ v: Float) { let x = Int16(clamping: Int(v.rounded())); d.append(UInt8(truncatingIfNeeded: x)); d.append(UInt8(truncatingIfNeeded: x >> 8)) }
        switch e {
        case .keyDown(let u, let m): d += [0x01, UInt8(u & 0xFF), m.rawValue]
        case .keyUp(let u, let m): d += [0x02, UInt8(u & 0xFF), m.rawValue]
        case .move(let x, let y): d.append(0x03); i16(x); i16(y)
        case .button(let b, let down): d += [0x04, b.rawValue, down ? 1 : 0]
        case .scroll(let x, let y): d.append(0x05); i16(x); i16(y)
        case .ping: d.append(0x06)
        }
        return d
    }
}
