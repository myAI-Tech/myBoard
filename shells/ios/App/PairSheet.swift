// PairSheet.swift: pair with a computer by typing the 6-digit code it shows.
//
// The code is checked by the core (SPAKE2): it never crosses the network, and a wrong one is
// refused by the computer. Networks that block Bonjour can use the computer's address instead.

import SwiftUI

struct PairSheet: View {
    let connection: Connection
    @Environment(\.dismiss) private var dismiss
    @State private var code = ""
    @State private var address = ""
    @State private var chosen: String?

    private var codeOK: Bool { isPairingCode(text: code) }

    var body: some View {
        NavigationStack {
            Form {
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
                Section("Code shown on the computer") {
                    TextField("6 digits", text: $code)
                        .keyboardType(.numberPad)
                        .font(.title2.monospacedDigit())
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
            .navigationTitle("Pair")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Pair") {
                        if !address.isEmpty {
                            connection.pair(address: address, code: code)
                        } else if let c = connection.computers.first(where: { $0.name == chosen }) ?? connection.computers.first {
                            connection.pair(c, code: code)
                        }
                        dismiss()
                    }
                    .disabled(!codeOK || (address.isEmpty && connection.computers.isEmpty))
                }
            }
        }
    }
}
