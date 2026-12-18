// Positions.swift: a computer for each way you hold the device.
//
// Open the Duo and type to your Mac; close it and it's the iPad; turn the phone over and it's
// the other computer. A "position" is the posture (open, closed, plain phone, tablet) plus which
// way up the screen is (sideways, sideways flipped, upright, upside down). Each can name one
// paired computer; turning the device into that position switches to it. Positions with none
// leave the connection as it is.
//
// Only computer names are kept, in this app's own UserDefaults (the keys stay in the Keychain).

import UIKit

enum Positions {
    /// The position now: the posture and which way up the screen is.
    static func current(_ posture: Posture) -> String {
        let scene = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first
        let way = switch scene?.effectiveGeometry.interfaceOrientation {
        case .landscapeLeft: "sideways"
        case .landscapeRight: "sideways-flipped"
        case .portraitUpsideDown: "upside-down"
        default: "upright"
        }
        return "\(posture).\(way)"
    }

    /// A short name for a position, for the menu ("Closed, sideways").
    static func title(_ position: String) -> String {
        let parts = position.split(separator: ".").map(String.init)
        let posture = switch parts.first {
        case "duoOpen", "duoThumbs": "Open"
        case "duoClosed": "Closed"
        case "pad": "Tablet"
        default: "Phone"
        }
        let way = (parts.last ?? "").replacingOccurrences(of: "-", with: " ")
        return "\(posture), \(way)"
    }

    private static func key(_ position: String) -> String { "computerFor.\(position)" }

    /// The computer chosen for this position, if any.
    static func computer(for position: String) -> String? {
        UserDefaults.standard.string(forKey: key(position))
    }

    /// Choose a computer for this position; `nil` stops switching here.
    static func set(_ name: String?, for position: String) {
        if let name { UserDefaults.standard.set(name, forKey: key(position)) }
        else { UserDefaults.standard.removeObject(forKey: key(position)) }
    }
}
