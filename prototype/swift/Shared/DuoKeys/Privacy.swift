// Privacy.swift: the rules that keep keystrokes between your phone and your computer, as code.
//
// - `LocalNetwork.isLocal`: only addresses on your own network (private, link-local, loopback)
//   may connect. Both ends check every connection with it.
// - `Redact.kind`: the only way Duo Keys describes an event in a log: its kind, never which key
//   or where the pointer went.
// - `DuoKeysLog`: in DEBUG builds, a running count of events by kind and the gaps between them.
//   Nothing in release builds; never key codes, never positions, never written to disk.
// - `DuoKeysStore`: every UserDefaults key Duo Keys writes. Settings and pairing codes only;
//   tests check nothing else is ever stored.
//
// Docs/DUOKEYS_PRIVACY.md lists every guarantee and where it is enforced.
//
// Layer: Core (shared by the iOS app and the DuoKeys Mac app).
// Key types: LocalNetwork, Redact, DuoKeysLog, DuoKeysStore.

import Foundation

enum LocalNetwork {
    /// Whether an IP address (text, as Network.framework reports it, maybe with a "%interface"
    /// suffix) is on the local network: IPv4 10/8, 172.16/12, 192.168/16, 169.254/16 (link-local),
    /// 127/8; IPv6 ::1, fe80::/10 (link-local), fc00::/7 (unique local). Anything else, such as
    /// a public internet address, is refused.
    /// Also counts as local: a public IPv6 address on the same /64 subnet as one of this
    /// device's own addresses (`onLinkPrefixes`, from `ownIPv6Prefixes()`). Home networks
    /// often give every device a public IPv6 address, and Bonjour may connect over it.
    static func isLocal(_ address: String, onLinkPrefixes: Set<String>) -> Bool {
        if isLocal(address) { return true }
        guard let p = prefix64(address) else { return false }
        return onLinkPrefixes.contains(p)
    }

    /// The first four 16-bit groups of an IPv6 address, written out in full ("2601:0:0:12"),
    /// or nil for anything that isn't IPv6.
    static func prefix64(_ address: String) -> String? {
        let host = (address.split(separator: "%").first.map(String.init) ?? address).lowercased()
        guard host.contains(":"), !host.contains(".") else { return nil }
        let halves = host.components(separatedBy: "::")
        guard halves.count <= 2 else { return nil }
        let head = halves[0].split(separator: ":").map(String.init)
        let tail = halves.count == 2 ? halves[1].split(separator: ":").map(String.init) : []
        let groups = halves.count == 2 ? head + Array(repeating: "0", count: max(0, 8 - head.count - tail.count)) + tail : head
        guard groups.count == 8 else { return nil }
        let nums = groups.prefix(4).compactMap { UInt16($0, radix: 16) }
        guard nums.count == 4 else { return nil }
        return nums.map { String($0, radix: 16) }.joined(separator: ":")
    }

    /// This device's own IPv6 /64 prefixes and IPv4 addresses (Wi-Fi and wired), read from
    /// its network interfaces.
    static func ownAddresses() -> (v4: [String], v6Prefixes: Set<String>) {
        var v4: [String] = [], v6 = Set<String>()
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0, let first = list else { return ([], []) }
        defer { freeifaddrs(list) }
        for p in sequence(first: first, next: { $0.pointee.ifa_next }) {
            let name = String(cString: p.pointee.ifa_name)
            guard name.hasPrefix("en"), let sa = p.pointee.ifa_addr else { continue }
            var buf = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            let len = socklen_t(sa.pointee.sa_family == UInt8(AF_INET6) ? MemoryLayout<sockaddr_in6>.size : MemoryLayout<sockaddr_in>.size)
            guard sa.pointee.sa_family == UInt8(AF_INET) || sa.pointee.sa_family == UInt8(AF_INET6),
                  getnameinfo(sa, len, &buf, socklen_t(buf.count), nil, 0, NI_NUMERICHOST) == 0 else { continue }
            let s = String(cString: buf)
            if sa.pointee.sa_family == UInt8(AF_INET) { v4.append(s) } else if let px = prefix64(s) { v6.insert(px) }
        }
        return (v4, v6)
    }

    static func isLocal(_ address: String) -> Bool {
        let host = address.split(separator: "%").first.map(String.init) ?? address
        let v4 = host.split(separator: ".").compactMap { UInt8($0) }
        if v4.count == 4, host.split(separator: ".").count == 4 {
            switch (v4[0], v4[1]) {
            case (10, _), (127, _), (192, 168), (169, 254): return true
            case (172, 16...31): return true
            default: return false
            }
        }
        let v6 = host.lowercased()
        guard v6.contains(":") else { return false }
        if v6 == "::1" { return true }
        // The first 16-bit group decides fe80::/10 and fc00::/7.
        let first = v6.hasPrefix(":") ? "0" : String(v6.split(separator: ":", omittingEmptySubsequences: false).first ?? "")
        guard let g = UInt16(first, radix: 16) else { return false }
        if g & 0xFFC0 == 0xFE80 { return true }
        if g & 0xFE00 == 0xFC00 { return true }
        // IPv4-mapped (::ffff:a.b.c.d).
        if v6.hasPrefix("::ffff:"), let tail = v6.split(separator: ":").last { return isLocal(String(tail)) }
        return false
    }
}

enum Redact {
    /// An event's kind and nothing more: "key", "pointer", "button", "scroll" or "ping".
    static func kind(_ e: InputEvent) -> String {
        switch e {
        case .keyDown, .keyUp: "key"
        case .move: "pointer"
        case .button: "button"
        case .scroll: "scroll"
        case .ping: "ping"
        }
    }
}

/// DEBUG-only counts of events by kind, printed every 500 events. Release builds do nothing.
enum DuoKeysLog {
    #if DEBUG
    nonisolated(unsafe) private static var counts: [String: Int] = [:]
    nonisolated(unsafe) private static var total = 0
    #endif

    static func note(_ e: InputEvent, side: String) {
        #if DEBUG
        counts[Redact.kind(e), default: 0] += 1
        total += 1
        if total % 500 == 0 { print("[DuoKeys \(side)] \(total) events: \(summary)") }
        #endif
    }

    /// "key 120, pointer 380" (counts only).
    static var summary: String {
        #if DEBUG
        return counts.sorted { $0.key < $1.key }.map { "\($0.key) \($0.value)" }.joined(separator: ", ")
        #else
        return ""
        #endif
    }
}

/// Everything Duo Keys keeps between launches: settings and the code for each paired Mac.
/// Never keystrokes or pointer movement.
enum DuoKeysStore {
    static let settings: Set<String> = [
        "duoKeys.idleDelay", "duoKeys.keyboardFraction", "duoKeys.splitOnPad", "duoKeys.oneHanded",
        "duoKeys.dock", "duoKeys.oneHandedOnPad", "duoKeys.transport", "duoKeys.pointerSpeed", "duoKeys.acceleration",
    ]
    /// The pairing code remembered for a Mac (by its Bonjour name).
    static func codeKey(_ mac: String) -> String { "duoKeys.code.\(mac)" }

    /// Whether a stored key is one of ours that is allowed to exist.
    static func isAllowed(_ key: String) -> Bool {
        settings.contains(key) || key.hasPrefix("duoKeys.code.") || key.hasPrefix("duoKeys.size.")
    }
}

/// The privacy promise in plain words, shown on both the phone and the Mac.
enum PrivacyText {
    static let points: [String] = [
        "What you type goes straight from your phone to your Mac over your own Wi-Fi, encrypted with a key made from the pairing code. Nothing goes to the internet, a server or the cloud.",
        "Only the phone you paired can connect, and only from your local network.",
        "Nothing you type or point at is saved, logged or kept: not on the phone, not on the Mac.",
        "No analytics, no tracking, no third-party code.",
        "The Mac app only types and clicks for you. It never reads your keyboard, your clipboard, your screen or other apps.",
    ]
    static let localNetworkDenied = "Duo Keys needs Local Network access to find your Mac. Nothing leaves your network."
}
