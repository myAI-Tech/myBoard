// Shared.swift: what the app and its widgets share (an App Group). Used by both targets.
//
// Privacy: only the names of the computers you've paired, and which one is the default. The
// keys stay in the app's Keychain, where the widgets can't read them; nothing typed is here
// (docs/PRIVACY.md, row 6).

import Foundation

enum Shared {
    /// The App Group both targets belong to (project.yml).
    static let group = "group.org.myai.myboard"
    private static var store: UserDefaults { UserDefaults(suiteName: group) ?? .standard }

    /// Paired computers, by name, for the switcher widget.
    static var computers: [String] {
        get { store.stringArray(forKey: "computers") ?? [] }
        set { store.set(newValue, forKey: "computers") }
    }

    /// The computer to connect to when the app opens (set by the switcher, or by picking one).
    static var defaultComputer: String? {
        get { store.string(forKey: "default") }
        set { store.set(newValue, forKey: "default") }
    }

    /// `myboard://connect`: open the app connected to the default computer (or `name`), in
    /// trackpad mode when `trackpad` is set. Only ever picks between computers already paired.
    static func connectLink(name: String? = nil, trackpad: Bool) -> URL {
        var c = URLComponents()
        c.scheme = "myboard"
        c.host = "connect"
        c.queryItems = [name.map { URLQueryItem(name: "name", value: $0) },
                        trackpad ? URLQueryItem(name: "trackpad", value: "1") : nil].compactMap { $0 }
        return c.url ?? URL(string: "myboard://connect")!
    }

    /// Reads a `myboard://connect` link: (computer name if given, trackpad?). `nil` otherwise.
    static func readConnectLink(_ url: URL) -> (name: String?, trackpad: Bool)? {
        guard url.scheme == "myboard", url.host == "connect" else { return nil }
        let items = URLComponents(url: url, resolvingAgainstBaseURL: false)?.queryItems ?? []
        let name = items.first { $0.name == "name" }?.value
        return (name, items.contains { $0.name == "trackpad" && $0.value == "1" })
    }
}
