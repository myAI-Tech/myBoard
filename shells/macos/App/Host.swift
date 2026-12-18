// Host.swift: runs the Rust host (`myboard-mac --app`, inside this app) and keeps what it says.
//
// The host prints one JSON line per note (hosts/macos/src/notes.rs): whether it can type, its
// addresses, the pairing code and link, who is connected. A note never carries anything
// typed, so nothing you type passes through this app. Commands go back one per line.

import Foundation
import Observation

@Observable
final class Host {
    /// macOS lets the host type (Accessibility).
    private(set) var canType = true
    /// The pairing code showing, and the link its QR code holds.
    private(set) var code: String?
    private(set) var link: String?
    /// The phone connected now, by name.
    private(set) var connected: String?
    /// The last thing worth showing: a wrong code, a disconnect, a problem.
    private(set) var message: String?
    private(set) var addresses: [String] = []
    private(set) var running = false

    @ObservationIgnored private var process: Process?
    @ObservationIgnored private var input: Pipe?

    /// Starts the host, once.
    func start() {
        guard process == nil, let url = Bundle.main.url(forAuxiliaryExecutable: "myboard-mac") else {
            if process == nil { message = "The host is missing from the app. Build it again in Xcode." }
            return
        }
        addresses = [] // the host says them again
        message = nil
        let p = Process()
        p.executableURL = url
        p.arguments = ["--app"]
        let out = Pipe(), inp = Pipe()
        p.standardOutput = out
        p.standardInput = inp
        var pending = Data()
        out.fileHandleForReading.readabilityHandler = { [weak self] handle in
            pending.append(handle.availableData)
            // Whole lines only; keep any partial one for next time.
            while let newline = pending.firstIndex(of: UInt8(ascii: "\n")) {
                let line = pending[pending.startIndex..<newline]
                pending.removeSubrange(pending.startIndex...newline)
                DispatchQueue.main.async { self?.read(Data(line)) }
            }
        }
        p.terminationHandler = { [weak self] _ in
            DispatchQueue.main.async {
                self?.running = false
                self?.process = nil
                self?.message = "The host stopped."
            }
        }
        do {
            try p.run()
            process = p
            input = inp
            running = true
        } catch {
            message = "Couldn't start the host: \(error.localizedDescription)"
        }
    }

    func stop() {
        process?.terminate()
        process = nil
    }

    /// Show a code (and QR code) to pair another phone.
    func pairNewPhone() { send("pair") }
    func stopPairing() { send("stop-pairing"); code = nil; link = nil }
    func forgetPhones() { send("forget") }

    private func send(_ command: String) {
        input?.fileHandleForWriting.write(Data((command + "\n").utf8))
    }

    /// One note from the host.
    private func read(_ line: Data) {
        guard let note = try? JSONSerialization.jsonObject(with: line) as? [String: Any],
              let kind = note["note"] as? String else { return }
        switch kind {
        case "can_type": canType = note["value"] as? Bool ?? false
        case "address": if let a = note["value"] as? String { addresses.append(a) }
        case "code": code = note["code"] as? String; link = note["link"] as? String
        case "paired": code = nil; link = nil; message = "Paired."
        case "connected": connected = note["name"] as? String; message = nil
        case "disconnected": connected = nil; message = note["why"] as? String
        case "wrong_code": message = "A phone typed the wrong code."
        case "too_many_tries": message = "Too many wrong codes, so here's a new one."
        case "forgot": message = "Forgot every paired phone."
        case "needs_access": canType = false
        case "no_bonjour": message = "Bonjour isn't available: connect by address."
        case "problem": message = note["text"] as? String
        default: break
        }
    }
}
