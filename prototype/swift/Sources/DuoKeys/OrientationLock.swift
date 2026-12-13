// OrientationLock.swift: which screen orientations the app allows right now. Duo Keys locks a
// plain iPhone sideways (or upright for one-handed) while it is open. The host app's delegate
// answers UIKit's question from `OrientationLock.mask` (see App/UnfoldPlaygroundApp.swift).
//
// Layer: Shell (UIKit). Part of Duo Keys, which depends on nothing outside its own folders.
// Key types: OrientationLock.

import UIKit

/// The orientations allowed right now: all of them, unless a screen locks some while it is open.
enum OrientationLock {
    static var mask: UIInterfaceOrientationMask = .all

    /// Locks to `mask` (nil: back to all) and asks the window to turn now if it must.
    static func set(_ newMask: UIInterfaceOrientationMask?) {
        mask = newMask ?? .all
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        for s in scenes {
            // Every controller on screen (a full-screen cover sits on top of the root) re-asks.
            var vc = s.keyWindow?.rootViewController
            while let v = vc { v.setNeedsUpdateOfSupportedInterfaceOrientations(); vc = v.presentedViewController }
            s.requestGeometryUpdate(.iOS(interfaceOrientations: mask)) { _ in }
        }
    }
}
