// DuoKeysApp.swift: the standalone Duo Keys app. It opens straight into the keyboard and
// trackpad; pairing, settings and the Privacy screen are behind the gear in its top bar.
//
// Built only from this folder, Sources/DuoKeys and Shared/DuoKeys, with nothing from the
// playground or the storybook. A clean build of the "DuoKeys" scheme proves that.
//
// Layer: Shell (app entry). Map: Docs/ENGINE.md › Duo Keys.

import SwiftUI
import UIKit

@main
struct DuoKeysApp: App {
    @UIApplicationDelegateAdaptor(DuoKeysAppDelegate.self) private var appDelegate
    /// Kept current by Duo Keys' own hinge reader (DuoKeysHinge.swift).
    @State private var device = DuoKeysDevice()

    var body: some Scene {
        WindowGroup {
            // The open Duo's hinge comes from the screen's "division" region; whether it's folded
            // shut comes from the hinge reader, which picks the big closed-Duo board.
            DuoKeysView(host: device, showsClose: false)
                .duoKeysHinge($device)
                .statusBarHidden()
        }
    }
}

/// Answers UIKit's "which orientations?" from `OrientationLock` (Duo Keys locks a slab phone
/// sideways, or upright for one-handed).
final class DuoKeysAppDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication, supportedInterfaceOrientationsFor window: UIWindow?) -> UIInterfaceOrientationMask {
        OrientationLock.mask
    }
}
