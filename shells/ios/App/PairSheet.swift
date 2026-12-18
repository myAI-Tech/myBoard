// PairSheet.swift: pair with a computer, or switch between the ones you've paired.
//
// Pair by scanning the QR code the computer shows (Scanner.swift) or by typing its 6-digit
// code. Either way the code is checked by the core (SPAKE2): it never crosses the network,
// and a wrong one is refused by the computer. A scan only fills in the form: you tap Pair.
// Networks that block Bonjour can use the computer's address instead.

import SwiftUI

struct PairSheet: View {
    let connection: Connection
    @Environment(\.dismiss) private var dismiss
    @State private var code = ""
    @State private var address = ""
    @State private var chosen: String?
    @State private var scanning = false
    /// Bumped to re-read the paired list after forgetting one.
    @State private var forgotten = 0

    private var codeOK: Bool { isPairingCode(text: code) }
    private var canPair: Bool { codeOK && !(address.isEmpty && connection.computers.isEmpty) }

    var body: some View {
        NavigationStack {
            Form {
                pairedComputers
                Section {
                    if Scanner.isAvailable {
                        Button { scanning = true } label: { Label("Scan the QR code", systemImage: "qrcode.viewfinder") }
                    }
                } footer: {
                    Text("Start myBoard on your computer: it shows a QR code and a 6-digit code.")
                }
                Section("Code shown on the computer") {
                    TextField("6 digits", text: $code)
                        .keyboardType(.numberPad)
                        .font(.title2.monospacedDigit())
                }
                Section("Computers on your network") {
                    if connection.computers.isEmpty {
                        Text("Looking… Start myBoard on your computer.").foregroundStyle(.secondary)
                    }
                    ForEach(connection.computers) { c in
                        Button { chosen = c.name } label: {
                            Label(c.name, systemImage: chosen == c.name ? "checkmark.circle.fill" : "desktopcomputer")
                        }
                    }
                }
                Section {
                    TextField("192.168.1.20:47800", text: $address)
                        .keyboardType(.numbersAndPunctuation)
                        .autocorrectionDisabled()
                } header: {
                    Text("Or the computer's address")
                } footer: {
                    Text("Only if it isn't listed above. The computer shows its address when it starts.")
                }
                if case .connected = connection.status {
                    Button("Disconnect", role: .destructive) { connection.disconnect(); dismiss() }
                }
            }
            .navigationTitle("Computers")
            .toolbar {
                // Over the number pad too: sideways, the bar at the top can scroll out of reach.
                ToolbarItemGroup(placement: .keyboard) {
                    Spacer()
                    Button("Pair") { pair() }.bold().disabled(!canPair)
                }
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Pair") { pair() }.disabled(!canPair)
                }
            }
            .sheet(isPresented: $scanning) {
                Scanner { link in
                    scanning = false
                    fill(link)
                }
                .ignoresSafeArea()
            }
            .onAppear {
                // Opened by a pairing link from outside the app: fill it in, don't pair yet.
                if let link = connection.offered {
                    connection.offered = nil
                    fill(link)
                }
            }
        }
    }

    /// Computers this phone already has a key for: tap to switch, swipe to forget.
    @ViewBuilder private var pairedComputers: some View {
        let names = connection.paired
        if !names.isEmpty {
            Section("Paired computers") {
                ForEach(names, id: \.self) { name in
                    let here = connection.computers.contains { $0.name == name }
                    Button {
                        connection.connect(named: name)
                        dismiss()
                    } label: {
                        HStack {
                            Label(name, systemImage: "desktopcomputer")
                            Spacer()
                            if connection.currentName == name {
                                Image(systemName: "checkmark").foregroundStyle(.tint)
                            } else if !here {
                                Text("not nearby").font(.caption).foregroundStyle(.secondary)
                            }
                        }
                    }
                    .disabled(!here)
                    .swipeActions {
                        Button("Forget", role: .destructive) {
                            Keychain.forget(name)
                            forgotten += 1
                        }
                    }
                }
            }
            .id(forgotten)
        }
    }

    /// What a scanned link says, filled into the form. Its address wins over a name: two
    /// computers can share a name (Bonjour then adds " (2)" to one), but the address is the
    /// computer that drew this QR code. The key is kept under the name the computer gave.
    private func fill(_ link: PairLink) {
        code = link.code
        address = link.addresses.first ?? ""
        // Tick a listed computer only when there's no address to go by: by name it could be
        // the wrong one.
        chosen = address.isEmpty ? link.name : nil
        pendingName = link.name
    }

    /// The computer's name from a scanned link, kept with the key when pairing by address.
    @State private var pendingName: String?

    private func pair() {
        if !address.isEmpty {
            connection.pair(address: address, code: code, name: pendingName)
        } else if let c = connection.computers.first(where: { $0.name == chosen }) ?? connection.computers.first {
            connection.pair(c, code: code)
        }
        dismiss()
    }
}
