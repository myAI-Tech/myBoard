// Wire.swift: what goes between the phone and the Mac, as bytes.
//
// Every message is a frame: a 2-byte length (big-endian), then a 1-byte kind, then its body.
// The pairing handshake (hello, challenge, proof, accepted, rejected) travels in the clear; after
// it, every input event goes inside a `sealed` frame, encrypted and signed (see Pairing.swift).
//
// An input event is a few bytes: key down/up with its HID code and modifiers, a pointer move,
// a button, a scroll. All of it is pure encode/decode, tested in DuoKeysTests.
//
// Layer: Core (shared). Map: Docs/ENGINE.md.
// Key types: InputEvent, Frame, FrameKind.

import Foundation

/// One thing the phone asks the Mac to do.
enum InputEvent: Equatable {
    case keyDown(usage: UInt16, mods: Modifiers)
    case keyUp(usage: UInt16, mods: Modifiers)
    /// Move the pointer by (dx, dy) points (+y down, as on screen).
    case move(dx: Float, dy: Float)
    case button(MouseButton, down: Bool)
    /// Scroll by (dx, dy) points (+dy scrolls content up, like a trackpad's natural scrolling).
    case scroll(dx: Float, dy: Float)
    /// Keeps the link alive; does nothing.
    case ping
}

enum MouseButton: UInt8, Equatable { case left = 0, right = 1 }

extension InputEvent {
    /// The event's bytes: a kind byte, then its fields (big-endian).
    func encoded() -> Data {
        var d = Data()
        switch self {
        case .keyDown(let u, let m): d.append(1); d.appendU16(u); d.append(m.rawValue)
        case .keyUp(let u, let m): d.append(2); d.appendU16(u); d.append(m.rawValue)
        case .move(let x, let y): d.append(3); d.appendF32(x); d.appendF32(y)
        case .button(let b, let down): d.append(4); d.append(b.rawValue); d.append(down ? 1 : 0)
        case .scroll(let x, let y): d.append(5); d.appendF32(x); d.appendF32(y)
        case .ping: d.append(6)
        }
        return d
    }

    /// Reads an event back; nil for anything malformed (never trust the bytes).
    static func decode(_ d: Data) -> InputEvent? {
        var r = ByteReader(d)
        guard let kind = r.u8() else { return nil }
        let e: InputEvent?
        switch kind {
        case 1, 2:
            guard let u = r.u16(), let m = r.u8() else { return nil }
            e = kind == 1 ? .keyDown(usage: u, mods: Modifiers(rawValue: m)) : .keyUp(usage: u, mods: Modifiers(rawValue: m))
        case 3, 5:
            guard let x = r.f32(), let y = r.f32(), x.isFinite, y.isFinite else { return nil }
            e = kind == 3 ? .move(dx: x, dy: y) : .scroll(dx: x, dy: y)
        case 4:
            guard let b = r.u8().flatMap(MouseButton.init(rawValue:)), let down = r.u8() else { return nil }
            e = .button(b, down: down != 0)
        case 6: e = .ping
        default: e = nil
        }
        return r.atEnd ? e : nil
    }
}

/// The kinds of frame on the wire.
enum FrameKind: UInt8 {
    /// Phone → Mac: a fresh nonce (16 bytes) and the phone's name.
    case hello = 1
    /// Mac → phone: the Mac's nonce (16 bytes).
    case challenge = 2
    /// Phone → Mac: proof it knows the pairing code (32 bytes).
    case proof = 3
    /// Mac → phone: the Mac's own proof (32 bytes); the link is open.
    case accepted = 4
    /// Mac → phone: a reason, as text.
    case rejected = 5
    /// Either way: an encrypted, signed event (see `SecureChannel`).
    case sealed = 6
}

struct Frame: Equatable {
    var kind: FrameKind
    var body: Data

    /// Length (2 bytes) + kind + body.
    func encoded() -> Data {
        var d = Data()
        d.appendU16(UInt16(body.count + 1))
        d.append(kind.rawValue)
        d.append(body)
        return d
    }

    /// Splits a byte stream into whole frames and the bytes left over for next time (TCP hands
    /// data over in arbitrary pieces). Unknown kinds are skipped.
    static func split(_ buffer: Data) -> (frames: [Frame], rest: Data) {
        var frames: [Frame] = []
        var b = Data(buffer)
        while b.count >= 2 {
            let len = Int(b[b.startIndex]) << 8 | Int(b[b.startIndex + 1])
            guard len >= 1, b.count >= 2 + len else { break }
            let kindByte = b[b.startIndex + 2]
            let body = b.subdata(in: (b.startIndex + 3)..<(b.startIndex + 2 + len))
            if let k = FrameKind(rawValue: kindByte) { frames.append(Frame(kind: k, body: body)) }
            b = b.subdata(in: (b.startIndex + 2 + len)..<b.endIndex)
        }
        return (frames, b)
    }
}

// MARK: - Byte helpers

extension Data {
    mutating func appendU16(_ v: UInt16) { append(UInt8(v >> 8)); append(UInt8(v & 0xFF)) }
    mutating func appendU32(_ v: UInt32) { for s in stride(from: 24, through: 0, by: -8) { append(UInt8((v >> UInt32(s)) & 0xFF)) } }
    mutating func appendF32(_ v: Float) { appendU32(v.bitPattern) }
}

/// Reads big-endian fields off the front of some bytes; every read can fail (nil) at the end.
struct ByteReader {
    private let bytes: [UInt8]
    private var i = 0
    init(_ d: Data) { bytes = [UInt8](d) }
    var atEnd: Bool { i == bytes.count }
    mutating func u8() -> UInt8? { guard i < bytes.count else { return nil }; defer { i += 1 }; return bytes[i] }
    mutating func u16() -> UInt16? { guard let a = u8(), let b = u8() else { return nil }; return UInt16(a) << 8 | UInt16(b) }
    mutating func u32() -> UInt32? { guard let a = u16(), let b = u16() else { return nil }; return UInt32(a) << 16 | UInt32(b) }
    mutating func f32() -> Float? { u32().map { Float(bitPattern: $0) } }
    mutating func rest() -> Data { defer { i = bytes.count }; return Data(bytes[i...]) }
    mutating func take(_ n: Int) -> Data? { guard i + n <= bytes.count else { return nil }; defer { i += n }; return Data(bytes[i..<(i + n)]) }
}
