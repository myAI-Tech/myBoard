// Device.swift: small facts about this device that the core needs. The pure decisions are
// plain functions; only `ownAddresses` asks the system.

import UIKit

enum Device {
    /// Which board fits how the device is held. Pure.
    ///
    /// - An iPad is always `.pad`.
    /// - A hinge down the screen means the Duo is open: `.duoOpen`, or `.duoThumbs` when the
    ///   back screen is the trackpad.
    /// - A Duo whose hinge says closed is on its outer screen: `.duoClosed`.
    /// - Otherwise a phone: sideways `.slab`, upright `.oneHanded`.
    static func posture(isPad: Bool, hasDivision: Bool, isClosedDuo: Bool, rearTrackpad: Bool, landscape: Bool) -> Posture {
        if isPad { return .pad }
        if hasDivision { return rearTrackpad ? .duoThumbs : .duoOpen }
        if isClosedDuo { return .duoClosed }
        return landscape ? .slab : .oneHanded
    }

    /// Points per millimetre, for key sizes in mm. Measured: iPhone about 6, iPad about 5.2.
    /// (A calibration setting should replace this; see docs/DEVICE_NOTES.md.)
    static var pointsPerMM: Double {
        UIDevice.current.userInterfaceIdiom == .pad ? 5.2 : 6.0
    }

    static var isPad: Bool { UIDevice.current.userInterfaceIdiom == .pad }

    /// This phone's own IP addresses. The core uses them to accept a public IPv6 address on
    /// our own subnet as local (home networks hand those out).
    static func ownAddresses() -> [String] {
        var list: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&list) == 0, let first = list else { return [] }
        defer { freeifaddrs(list) }
        return sequence(first: first, next: { $0.pointee.ifa_next }).compactMap { entry in
            guard let sa = entry.pointee.ifa_addr else { return nil }
            let family = Int32(sa.pointee.sa_family)
            guard family == AF_INET || family == AF_INET6 else { return nil }
            var host = [CChar](repeating: 0, count: Int(NI_MAXHOST))
            let len = socklen_t(family == AF_INET ? MemoryLayout<sockaddr_in>.size : MemoryLayout<sockaddr_in6>.size)
            guard getnameinfo(sa, len, &host, socklen_t(host.count), nil, 0, NI_NUMERICHOST) == 0 else { return nil }
            return String(cString: host)
        }
    }
}
