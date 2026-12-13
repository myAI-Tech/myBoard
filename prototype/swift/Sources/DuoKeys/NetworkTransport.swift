// NetworkTransport.swift: the phone's side of the network link to the Mac helper app.
//
// Finds Macs running the DuoKeys Mac app over Bonjour (`_dukeys._tcp`), connects, runs the
// pairing handshake (Pairing.swift) with the code the Mac shows, then sends input events
// encrypted. The code that worked is remembered per Mac, so next time it reconnects by itself.
//
// Layer: Shell (Network.framework). Map: Docs/ENGINE.md.
// Key types: NetworkTransport.

import Foundation
import Network
import Observation
import UIKit
import QuartzCore

@Observable
final class NetworkTransport: InputTransport {
    enum Status: Equatable {
        case searching
        /// Found a Mac, not paired yet: the code is needed.
        case found(String)
        case pairing(String)
        case connected(String)
        case failed(String)
        /// iOS refused Local Network access (the permission prompt was declined).
        case localNetworkDenied

        var text: String {
            switch self {
            case .searching: "Looking for your Mac…"
            case .found(let n): "Found \(n): tap here to pair"
            case .pairing(let n): "Pairing with \(n)…"
            case .connected(let n): "Connected to \(n)"
            case .failed(let why): why
            case .localNetworkDenied: "Local Network access is off"
            }
        }
        var isConnected: Bool { if case .connected = self { true } else { false } }
    }

    /// A Mac found on the network.
    struct Mac: Identifiable, Equatable {
        var name: String
        var endpoint: NWEndpoint
        var id: String { name }
    }

    private(set) var status: Status = .searching
    private(set) var macs: [Mac] = []
    /// What to show when not connected: a Mac we can see, or still looking.
    private var idle: Status { macs.first.map { .found($0.name) } ?? .searching }

    @ObservationIgnored private var browser: NWBrowser?
    @ObservationIgnored private var conn: FramedConnection?
    @ObservationIgnored private var channel: SecureChannel?
    @ObservationIgnored private var pending: (mac: Mac, code: String, nonce: Data, key: SymmetricKeyBox?)?
    @ObservationIgnored private var pingTimer: Timer?

    /// CryptoKit's key isn't Equatable-friendly in a tuple; a tiny box keeps it.
    private struct SymmetricKeyBox { let channel: SecureChannel; let server: Data }

    private static func savedCodeKey(_ mac: String) -> String { DuoKeysStore.codeKey(mac) }

    func start() {
        guard browser == nil else { return }
        #if DEBUG
        // Screenshot hook: `-duoKeysDenied YES` shows the Local Network refusal.
        if UserDefaults.standard.bool(forKey: "duoKeysDenied") { status = .localNetworkDenied; return }
        #endif
        // The local domain only: no wide-area Bonjour.
        let b = NWBrowser(for: .bonjour(type: Pairing.serviceType, domain: "local."), using: FramedConnection.parameters)
        b.stateUpdateHandler = { [weak self] state in
            guard let self else { return }
            switch state {
            case .waiting(let e), .failed(let e):
                if Self.isPolicyDenied(e) { self.status = .localNetworkDenied }
                else if case .failed = state { self.status = .failed("Can't search the network: \(e.localizedDescription)") }
            case .ready:
                if self.status == .localNetworkDenied { self.status = .searching }
            default: break
            }
        }
        b.browseResultsChangedHandler = { [weak self] results, _ in
            guard let self else { return }
            self.macs = results.compactMap { r in
                if case .service(let name, _, _, _) = r.endpoint { return Mac(name: name, endpoint: r.endpoint) }
                return nil
            }.sorted { $0.name < $1.name }
            // Say so the moment a Mac shows up (never "looking…" with a Mac right there).
            if self.conn == nil, let m = self.macs.first, self.status == .searching || { if case .found = self.status { true } else { false } }() {
                self.status = .found(m.name)
            } else if self.macs.isEmpty, case .found = self.status { self.status = .searching }
            #if DEBUG
            // Test hook: `-duoKeysConnectCode 123456` pairs with the first Mac found.
            if self.conn == nil, let m = self.macs.first, let c = UserDefaults.standard.string(forKey: "duoKeysConnectCode") {
                UserDefaults.standard.removeObject(forKey: "duoKeysConnectCode")
                self.connect(m, code: c); return
            }
            #endif
            // A Mac we paired with before: reconnect with its code.
            if self.conn == nil, let m = self.macs.first(where: { UserDefaults.standard.string(forKey: Self.savedCodeKey($0.name)) != nil }),
               let code = UserDefaults.standard.string(forKey: Self.savedCodeKey(m.name)) {
                self.connect(m, code: code)
            }
        }
        b.start(queue: .main)
        browser = b
    }

    /// The error iOS gives when Local Network access is denied (DNS-SD "policy denied").
    static func isPolicyDenied(_ e: NWError) -> Bool {
        if case .dns(let code) = e { return code == DNSServiceErrorType(kDNSServiceErr_PolicyDenied) }
        return false
    }

    /// Asks again after the user changed the setting: a fresh browser.
    func retry() {
        browser?.cancel(); browser = nil
        status = .searching
        start()
    }

    func stop() {
        browser?.cancel(); browser = nil
        disconnect()
    }

    func disconnect() {
        pingTimer?.invalidate(); pingTimer = nil
        conn?.cancel(); conn = nil
        channel = nil
        pending = nil
        if status.isConnected { status = idle }
    }

    /// The fallback for networks that block Bonjour: connect to "address:port" as shown in the
    /// Mac's menu (only local addresses).
    func connect(address: String, code: String) {
        guard let (host, port) = Self.parse(address) else { status = .failed("Type the address as shown on the Mac, like 192.168.1.20:57007."); return }
        guard LocalNetwork.isLocal(host, onLinkPrefixes: LocalNetwork.ownAddresses().v6Prefixes) else {
            status = .failed("That address isn't on your local network."); return
        }
        connect(Mac(name: host, endpoint: .hostPort(host: NWEndpoint.Host(host), port: port)), code: code)
    }

    /// "192.168.1.20:57007" or "[fe80::1]:57007" into a host and a port. Pure.
    static func parse(_ address: String) -> (String, NWEndpoint.Port)? {
        let a = address.trimmingCharacters(in: .whitespaces)
        let host: Substring, portText: Substring
        if a.hasPrefix("["), let close = a.firstIndex(of: "]") {
            host = a[a.index(after: a.startIndex)..<close]
            portText = a[a.index(after: close)...].drop { $0 == ":" }
        } else if let colon = a.lastIndex(of: ":"), a.filter({ $0 == ":" }).count == 1 {
            host = a[..<colon]; portText = a[a.index(after: colon)...]
        } else { return nil }
        guard !host.isEmpty, let n = UInt16(portText), let port = NWEndpoint.Port(rawValue: n) else { return nil }
        return (String(host), port)
    }

    /// Connects and pairs with `code` (6 digits, as shown on the Mac).
    func connect(_ mac: Mac, code: String) {
        disconnect()
        guard Pairing.isWellFormed(code) else { status = .failed("The code is 6 digits."); return }
        status = .pairing(mac.name)
        let c = FramedConnection(NWConnection(to: mac.endpoint, using: FramedConnection.parameters))
        let nonce = Pairing.nonce()
        pending = (mac, code, nonce, nil)
        c.onState = { [weak self, weak c] s in
            guard let self, let c, self.conn === c else { return }
            switch s {
            case .ready:
                // Only ever talk to a peer on the local network.
                guard FramedConnection.isLocalPeer(c.connection) else {
                    self.status = .failed("\(mac.name) isn't on your local network."); self.disconnect(); return
                }
                var body = nonce
                body.append(Data(UIDevice.current.name.utf8.prefix(60)))
                c.send(Frame(kind: .hello, body: body))
            case .waiting(let e) where Self.isPolicyDenied(e):
                self.status = .localNetworkDenied
            case .failed(let e):
                self.conn = nil
                if case .pairing = self.status { self.status = .failed("Couldn't reach \(mac.name) (\(e.localizedDescription)).") }
                else if self.status.isConnected { self.status = self.idle }
            case .cancelled:
                self.conn = nil
                if case .pairing = self.status { self.status = .failed("\(mac.name) closed the connection. Check the code and try again.") }
                else if self.status.isConnected { self.status = self.idle }
            default: break
            }
        }
        c.onFrame = { [weak self] f in self?.handle(f) }
        conn = c
        c.start()
    }

    /// The last round trip to the Mac (a ping and its echo), milliseconds. Timing only.
    @ObservationIgnored private(set) var roundTripMS: Double?
    @ObservationIgnored private var pingSentAt: CFTimeInterval?

    private func handle(_ f: Frame) {
        if f.kind == .sealed {
            // The Mac's echo of our ping: the round trip.
            guard let ch = channel, let (next, e) = ch.open(f.body) else { return }
            channel = next
            if case .ping = e, let t = pingSentAt { roundTripMS = (CACurrentMediaTime() - t) * 1000; pingSentAt = nil }
            return
        }
        guard let p = pending else { return }
        switch f.kind {
        case .challenge where f.body.count == Pairing.nonceLength:
            let key = Pairing.key(code: p.code, client: p.nonce, server: f.body)
            pending?.key = SymmetricKeyBox(channel: SecureChannel(key: key), server: f.body)
            conn?.send(Frame(kind: .proof, body: Pairing.proof(key, role: .phone, client: p.nonce, server: f.body)))
        case .accepted:
            // The Mac must prove it knows the code too, or we send it nothing.
            guard let box = p.key, Pairing.verify(f.body, key: box.channel.key, role: .mac, client: p.nonce, server: box.server) else {
                status = .failed("That Mac didn't prove the code."); disconnect(); return
            }
            channel = box.channel
            UserDefaults.standard.set(p.code, forKey: Self.savedCodeKey(p.mac.name))
            status = .connected(p.mac.name)
            pending = nil
            pingTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
                self?.pingSentAt = CACurrentMediaTime()
                self?.send(.ping)
            }
        case .rejected:
            UserDefaults.standard.removeObject(forKey: Self.savedCodeKey(p.mac.name))
            status = .failed(String(decoding: f.body, as: UTF8.self))
            disconnect()
        default: break
        }
    }

    /// Sends one event if paired; dropped otherwise.
    func send(_ e: InputEvent) {
        guard let ch = channel, let c = conn, let (next, data) = ch.seal(e) else { return }
        DuoKeysLog.note(e, side: "phone")
        channel = next
        c.send(Frame(kind: .sealed, body: data))
    }

    /// Forgets the saved code for a Mac (so it asks again).
    func forget(_ mac: Mac) { UserDefaults.standard.removeObject(forKey: Self.savedCodeKey(mac.name)) }
}
