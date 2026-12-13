// Pairing.swift: proving both ends know the 6-digit code, and locking the link with it.
//
// The Mac shows a code. The phone sends a random nonce (hello), the Mac answers with its own
// (challenge). Both turn code + nonces into a 256-bit key (HKDF-SHA256). The phone proves it
// has the key with an HMAC (proof); the Mac checks it, and proves itself back (accepted). The
// code itself never crosses the network.
//
// After that, every event travels in a `SecureChannel`: encrypted and signed with
// ChaChaPoly under that key, with a sequence number so an old message can't be replayed. The
// Mac drops anything that doesn't open.
//
// A prototype's limit: someone recording the handshake could try all million codes offline.
// The Mac changes its code after 5 wrong tries, and a stronger exchange (a PAKE such as SRP) is
// the upgrade if this goes further.
//
// Layer: Core (shared). Map: Docs/ENGINE.md.
// Key types: Pairing, SecureChannel.

import Foundation
import CryptoKit

enum Pairing {
    static let serviceType = "_dukeys._tcp"
    static let nonceLength = 16

    /// A fresh random 6-digit code ("042917").
    static func newCode() -> String { String(format: "%06d", Int.random(in: 0..<1_000_000)) }

    /// Whether a typed code has the right shape.
    static func isWellFormed(_ code: String) -> Bool { code.count == 6 && code.allSatisfy(\.isASCII) && code.allSatisfy(\.isNumber) }

    static func nonce() -> Data { Data((0..<nonceLength).map { _ in UInt8.random(in: 0...255) }) }

    /// The session key both ends derive from the code and the two nonces.
    static func key(code: String, client: Data, server: Data) -> SymmetricKey {
        HKDF<SHA256>.deriveKey(inputKeyMaterial: SymmetricKey(data: Data(code.utf8)), salt: client + server,
                               info: Data("dukeys v1".utf8), outputByteCount: 32)
    }

    /// Which side a proof speaks for (so the Mac can't just echo the phone's proof back).
    enum Role: String { case phone, mac }

    static func proof(_ key: SymmetricKey, role: Role, client: Data, server: Data) -> Data {
        Data(HMAC<SHA256>.authenticationCode(for: Data(role.rawValue.utf8) + client + server, using: key))
    }

    /// Constant-time check of a proof.
    static func verify(_ proof: Data, key: SymmetricKey, role: Role, client: Data, server: Data) -> Bool {
        HMAC<SHA256>.isValidAuthenticationCode(proof, authenticating: Data(role.rawValue.utf8) + client + server, using: key)
    }
}

/// An open, paired link's encryption: seals outgoing events, opens incoming ones. A value: each
/// seal or open returns the next channel state along with its result.
struct SecureChannel {
    let key: SymmetricKey
    /// The last sequence number sent, and the highest received.
    var sent: UInt32 = 0
    var received: UInt32 = 0

    init(key: SymmetricKey) { self.key = key }

    /// Seq (4 bytes) + event, encrypted and signed.
    func seal(_ e: InputEvent) -> (SecureChannel, Data)? {
        var next = self
        next.sent &+= 1
        var plain = Data()
        plain.appendU32(next.sent)
        plain.append(e.encoded())
        guard let box = try? ChaChaPoly.seal(plain, using: key) else { return nil }
        return (next, box.combined)
    }

    /// The event inside, or nil when it doesn't open (wrong key, tampered) or is a replay.
    func open(_ data: Data) -> (SecureChannel, InputEvent)? {
        guard let box = try? ChaChaPoly.SealedBox(combined: data),
              let plain = try? ChaChaPoly.open(box, using: key) else { return nil }
        var r = ByteReader(plain)
        guard let seq = r.u32(), seq > received, let e = InputEvent.decode(r.rest()) else { return nil }
        var next = self
        next.received = seq
        return (next, e)
    }
}
