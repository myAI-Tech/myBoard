// Keychain.swift: keeps each computer's paired key in the iOS Keychain.
//
// Privacy: the key stays on this device. "ThisDeviceOnly" means it is never synced to iCloud
// or restored onto another phone. Nothing else is stored: no codes, nothing typed.

import Foundation
import Security

enum Keychain {
    private static let service = "myBoard paired key"

    private static func query(_ computer: String) -> [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: service,
         kSecAttrAccount as String: computer]
    }

    /// The key kept for this computer, if it was paired.
    static func key(for computer: String) -> Data? {
        var q = query(computer)
        q[kSecReturnData as String] = true
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess else { return nil }
        return out as? Data
    }

    /// Keeps a new key (replacing any old one).
    static func save(_ key: Data, for computer: String) {
        forget(computer)
        var q = query(computer)
        q[kSecValueData as String] = key
        q[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        SecItemAdd(q as CFDictionary, nil)
        shareNames()
    }

    /// Every computer with a kept key, by name.
    static func computers() -> [String] {
        let q: [String: Any] = [kSecClass as String: kSecClassGenericPassword,
                                kSecAttrService as String: service,
                                kSecReturnAttributes as String: true,
                                kSecMatchLimit as String: kSecMatchLimitAll]
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess,
              let items = out as? [[String: Any]] else { return [] }
        return items.compactMap { $0[kSecAttrAccount as String] as? String }.sorted()
    }

    static func forget(_ computer: String) {
        SecItemDelete(query(computer) as CFDictionary)
        if Shared.defaultComputer == computer { Shared.defaultComputer = nil }
        shareNames()
    }

    /// Tells the widgets which computers are paired: names only, never keys (Shared.swift).
    static func shareNames() {
        Shared.computers = computers()
        WidgetReload.all()
    }
}
