// DuoKeysHinge.swift: Duo Keys' own small hinge reader, so the standalone app knows when the
// Duo is folded shut (and gets the big closed-Duo board) without the playground's HingeMonitor.
//
// - `DuoKeysDevice.reading(hasHinge:isClosed:pointsPerMM:)`: pure; turns one hinge reading into
//   the value Duo Keys lays out from.
// - `DeviceClass.pick(isPad:hasDivision:host:)`: pure; which board a screen gets.
// - `.duoKeysHinge($device)`: the shell; SwiftUI's `onHingeChange` (iOS 27.1) feeds it.
//
// Layer: Core (the two functions) + Shell (the modifier). Map: Docs/ENGINE.md › Duo Keys.

import SwiftUI

extension DuoKeysDevice {
    /// One hinge reading as Duo Keys sees it: no hinge at all, or a hinge and whether it's shut.
    static func reading(hasHinge: Bool, isClosed: Bool, pointsPerMM: Double = 6) -> DuoKeysDevice {
        DuoKeysDevice(pointsPerMM: pointsPerMM, hasHinge: hasHinge, isClosed: hasHinge && isClosed)
    }
}

extension DeviceClass {
    /// Which board this screen gets. An iPad is always `.pad`. A screen split by a hinge (the
    /// open Duo) is `.duo`. A Duo whose hinge says closed is `.duoClosed` (its outer screen).
    /// Anything else is a plain `.phone`.
    static func pick(isPad: Bool, hasDivision: Bool, host: DuoKeysDevice) -> DeviceClass {
        if isPad { return .pad }
        if hasDivision { return .duo }
        if host.hasHinge == true && host.isClosed { return .duoClosed }
        return .phone
    }
}

extension View {
    /// Keeps `device` up to date from the hinge (for the standalone app).
    func duoKeysHinge(_ device: Binding<DuoKeysDevice>) -> some View {
        onHingeChange { _, context in
            let ppmm = device.wrappedValue.pointsPerMM
            if let h = context.hinge {
                device.wrappedValue = .reading(hasHinge: true, isClosed: h.status == .closed, pointsPerMM: ppmm)
            } else {
                device.wrappedValue = .reading(hasHinge: false, isClosed: false, pointsPerMM: ppmm)
            }
        }
    }
}
