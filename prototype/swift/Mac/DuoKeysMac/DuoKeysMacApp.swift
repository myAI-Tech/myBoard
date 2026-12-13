// DuoKeysMacApp.swift: the DuoKeys menu-bar app. A keyboard icon in the menu bar; its menu
// shows the pairing code, the connected phone, Pause input, Disconnect and the Accessibility
// permission.
//
// Run it from Xcode (scheme "DuoKeys Mac"), grant Accessibility when asked, then open Duo Keys
// on the phone and type the code.
//
// Layer: Shell (SwiftUI MenuBarExtra). Map: Docs/ENGINE.md.
// Key types: DuoKeysMacApp.

import SwiftUI

@main
struct DuoKeysMacApp: App {
    @State private var server = DuoKeysServer()

    var body: some Scene {
        MenuBarExtra {
            menu
        } label: {
            Image(systemName: server.paused ? "keyboard.badge.ellipsis" : "keyboard")
                .onAppear { server.start() }
        }
        .menuBarExtraStyle(.window)
    }

    private var menu: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Duo Keys").font(.headline)
            Text(server.status.text).foregroundStyle(.secondary)
            GroupBox {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Pairing code").font(.caption).foregroundStyle(.secondary)
                    Text(server.code.prefix(3) + " " + server.code.suffix(3))
                        .font(.system(size: 30, weight: .semibold, design: .monospaced))
                    Button("New code") { server.newCode() }.font(.caption)
                    if !server.address.isEmpty {
                        Text("If the phone can't find this Mac, use Connect by address: \(server.address)")
                            .font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            LabeledContent("Can type on this Mac", value: server.trusted ? "Yes" : "No")
                .font(.callout).foregroundStyle(server.trusted ? Color.primary : Color.orange)
            if !server.trusted {
                VStack(alignment: .leading, spacing: 6) {
                    Text("To type and move the pointer for you, Duo Keys needs to be allowed under Privacy & Security › Accessibility. It only sends keys and clicks from your paired phone; it never reads what you type on this Mac.")
                        .font(.callout).fixedSize(horizontal: false, vertical: true)
                    HStack {
                        Button("Open Settings") { server.refreshTrust(prompt: true); MacInjector.openAccessibilitySettings() }
                        Button("Check again") { server.refreshTrust() }
                    }
                    Text("Already switched on but still No? After a rebuild macOS can stop matching the app: select DuoKeys in that list, remove it with −, add it again with + (or switch it off and on), then quit and reopen DuoKeys.")
                        .font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                }
                .padding(8)
                .background(Color.orange.opacity(0.15), in: RoundedRectangle(cornerRadius: 8))
            }
            VStack(alignment: .leading, spacing: 2) {
                Text("Events from the phone: \(server.counters.received) received, \(server.counters.posted) typed, \(server.counters.held) held back (\(server.counters.perSecond)/s now)")
                if !server.counters.lastHeld.isEmpty { Text(server.counters.lastHeld) }
            }
            .font(.caption).foregroundStyle(.secondary)
            Button("Test: type \"duo\" here") { server.testType() }
            DisclosureGroup("Privacy") {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(PrivacyText.points, id: \.self) { Text("• " + $0).font(.caption).fixedSize(horizontal: false, vertical: true) }
                }
            }
            Toggle("Pause input", isOn: $server.paused)
            HStack {
                Button("Disconnect") { server.disconnect() }
                Spacer()
                Button("Quit") { NSApplication.shared.terminate(nil) }
            }
        }
        .padding(14)
        .frame(width: 280)
        .onAppear { server.refreshTrust() }
    }
}
