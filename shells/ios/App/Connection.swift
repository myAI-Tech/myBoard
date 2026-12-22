// Connection.swift: finds your computer and moves bytes between it and the core's `Link`.
//
// Network.framework does the plumbing: NWBrowser finds computers running myBoard
// (`_myboard._tcp`, local network only) and NWConnection is the socket. Everything that goes
// over it comes from `Link` (generated from the Rust core): pairing, the encrypted channel,
// sealing each event. This file never looks inside the bytes.
//
// In Bluetooth mode (BluetoothKeyboard.swift) events go there instead: the search goes on, so
// you can switch back, but nothing on the network is connected to.

import Foundation
import Network
import Observation
import UIKit

@Observable
final class Connection {
    enum Status: Equatable {
        case searching
        /// A computer is on the network but not paired: tap to pair.
        case found(String)
        case connecting(String)
        case connected(String)
        case failed(String)
        /// Bluetooth mode, before a computer connects (or why it can't).
        case bluetooth(String)
        /// iOS's Local Network permission is off.
        case localNetworkDenied

        var text: String {
            switch self {
            case .searching: "Looking for your computer…"
            case .found(let name): "Found \(name): tap to pair"
            case .connecting(let name): "Connecting to \(name)…"
            case .connected(let name): "Connected to \(name)"
            case .failed(let why): why
            case .bluetooth(let news): news
            case .localNetworkDenied: "Local Network access is off"
            }
        }
        var isConnected: Bool { if case .connected = self { true } else { false } }
    }

    /// A computer seen on the network (or typed in by address).
    struct Computer: Identifiable, Equatable {
        var name: String
        var endpoint: NWEndpoint
        var id: String { name }
    }

    private(set) var status: Status = .searching
    private(set) var computers: [Computer] = []
    /// The last ping's round trip, milliseconds.
    private(set) var roundTripMS: Double?
    /// Paused: nothing is sent at all (the link stays up).
    var paused = false { didSet { if paused { bluetooth.letGo() } } }
    /// The phone as an ordinary Bluetooth keyboard, with nothing on the computer.
    let bluetooth = BluetoothKeyboard()
    /// A pairing link that arrived from outside the app (the system camera, a tapped link):
    /// the pairing sheet opens filled in, and you still tap Pair.
    var offered: PairLink?
    /// Computers this phone has a key for, by name.
    var paired: [String] { Keychain.computers() }
    /// The computer connected (or connecting) now.
    var currentName: String? { bluetooth.isOn ? "Bluetooth" : current?.name }

    @ObservationIgnored private var browser: NWBrowser?
    @ObservationIgnored private var socket: NWConnection?
    @ObservationIgnored private var link = Link()
    @ObservationIgnored private var current: Computer?
    @ObservationIgnored private var pingTimer: Timer?
    @ObservationIgnored private var pingSentAt: Date?

    /// TCP with no delay (one frame per event goes out at once), never over cellular.
    private static var parameters: NWParameters {
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        let p = NWParameters(tls: nil, tcp: tcp)
        p.prohibitedInterfaceTypes = [.cellular]
        return p
    }

    // MARK: Finding computers

    func start() {
        guard browser == nil else { return }
        Keychain.shareNames() // the widgets learn computers paired before they existed
        bluetooth.onChange = { [weak self] in self?.showBluetooth() }
        if BluetoothKeyboard.wasOn { bluetooth.start() }
        let b = NWBrowser(for: .bonjour(type: "_myboard._tcp", domain: "local."), using: Self.parameters)
        b.stateUpdateHandler = { [weak self] state in
            guard let self, !bluetooth.isOn else { return }
            if case .waiting(let e) = state, Self.isPolicyDenied(e) { status = .localNetworkDenied }
            if case .failed(let e) = state { status = Self.isPolicyDenied(e) ? .localNetworkDenied : .failed("Can't search the network.") }
        }
        b.browseResultsChangedHandler = { [weak self] results, _ in
            guard let self else { return }
            computers = results.compactMap { r in
                if case .service(let name, _, _, _) = r.endpoint { return Computer(name: name, endpoint: r.endpoint) }
                return nil
            }.sorted { $0.name < $1.name }
            guard socket == nil, !bluetooth.isOn else { return }
            connectToKnown()
        }
        b.start(queue: .main)
        browser = b
    }

    /// A computer we paired with before: connect by itself, the default one first. Otherwise
    /// say we found one.
    private func connectToKnown() {
        let paired = computers.filter { Keychain.key(for: $0.name) != nil }
        if let known = paired.first(where: { $0.name == Shared.defaultComputer }) ?? paired.first {
            connect(known)
        } else if let first = computers.first {
            status = .found(first.name)
        } else {
            status = .searching
        }
    }

    // MARK: Bluetooth mode

    /// Switch between Bluetooth and the network.
    func useBluetooth(_ on: Bool) {
        guard on != bluetooth.isOn else { return }
        if on {
            disconnect()
            bluetooth.start()
        } else {
            bluetooth.stop()
            retry() // a fresh search, which also reports a missing Local Network permission
        }
    }

    private func showBluetooth() {
        switch bluetooth.state {
        case .off: break // the network says what's next
        case .starting: status = .bluetooth("Starting Bluetooth…")
        case .waiting: status = .bluetooth("Bluetooth: waiting for a computer")
        case .connected: status = .connected("Bluetooth")
        case .unavailable(let why): status = .bluetooth(why)
        }
    }

    /// The error iOS gives when Local Network access is denied.
    private static func isPolicyDenied(_ e: NWError) -> Bool {
        if case .dns(let code) = e { return code == DNSServiceErrorType(kDNSServiceErr_PolicyDenied) }
        return false
    }

    /// Ask again after the person changed the setting.
    func retry() {
        browser?.cancel()
        browser = nil
        status = .searching
        start()
    }

    // MARK: Connecting

    /// Connect with the key kept from pairing.
    func connect(_ computer: Computer) {
        guard let key = Keychain.key(for: computer.name) else { status = .found(computer.name); return }
        open(computer) { link in try link.startConnecting(key: key, phoneName: UIDevice.current.name) }
    }

    /// Pair with the code the computer shows.
    func pair(_ computer: Computer, code: String) {
        open(computer) { link in try link.startPairing(code: code, phoneName: UIDevice.current.name) }
    }

    /// Connect to `name` (or the default computer), if it's paired and not already connected.
    /// Called when the app opens from a widget, and whenever it comes back to the front: the
    /// switcher widget may have changed the default meanwhile.
    func useDefault(_ name: String? = nil) {
        guard !bluetooth.isOn, let name = name ?? Shared.defaultComputer, Keychain.key(for: name) != nil,
              name != currentName else { return }
        Shared.defaultComputer = name
        // Not found on the network yet: the search connects to the default when it is.
        if computers.contains(where: { $0.name == name }) { connect(named: name) }
    }

    /// Switch to another paired computer, and make it the default. Not in Bluetooth mode:
    /// turning the phone mustn't move your typing off the computer it's going to.
    func connect(named name: String) {
        guard !bluetooth.isOn else { return }
        Shared.defaultComputer = name
        WidgetReload.all()
        guard let c = computers.first(where: { $0.name == name }) else {
            status = .failed("\(name) isn't on this network right now.")
            return
        }
        connect(c)
    }

    /// The fallback for networks that block Bonjour: "192.168.1.20:47800", as the computer
    /// shows it. Only local addresses are allowed. `name`: what to keep the key under (the
    /// computer's Bonjour name, from a scanned link); the address itself otherwise.
    func pair(address: String, code: String, name: String? = nil) {
        let parts = address.trimmingCharacters(in: .whitespaces).split(separator: ":")
        guard parts.count == 2, let port = NWEndpoint.Port(String(parts[1])) else {
            status = .failed("Type the address as the computer shows it, like 192.168.1.20:47800.")
            return
        }
        let host = String(parts[0])
        guard isLocalAddress(address: host, ownAddresses: Device.ownAddresses()) else {
            status = .failed("That address isn't on your local network.")
            return
        }
        pair(Computer(name: name ?? host, endpoint: .hostPort(host: .init(host), port: port)), code: code)
    }

    func disconnect() {
        pingTimer?.invalidate()
        pingTimer = nil
        socket?.cancel()
        socket = nil
        current = nil
    }

    /// Opens a socket and, once it's ready, writes the link's first bytes.
    private func open(_ computer: Computer, start: @escaping (Link) throws -> Data) {
        bluetooth.stop() // pairing or connecting over the network ends Bluetooth mode
        disconnect()
        let link = Link()
        self.link = link
        current = computer
        status = .connecting(computer.name)
        let s = NWConnection(to: computer.endpoint, using: Self.parameters)
        s.stateUpdateHandler = { [weak self, weak s] state in
            guard let self, let s, s === socket else { return }
            switch state {
            case .ready:
                // Only ever talk to the local network (checked again, on the real address).
                guard isLocalPeer(s) else { fail("\(computer.name) isn't on your local network."); return }
                do { write(try start(link)) } catch { fail(error.localizedDescription) }
                receive(on: s)
            case .waiting(let e) where Self.isPolicyDenied(e):
                status = .localNetworkDenied
            case .failed:
                hungUp()
            default:
                break
            }
        }
        socket = s
        s.start(queue: .main)
    }

    private func isLocalPeer(_ s: NWConnection) -> Bool {
        guard case .hostPort(let host, _)? = s.currentPath?.remoteEndpoint else { return false }
        // Drop any "%en0" zone suffix before checking.
        let address = "\(host)".split(separator: "%").first.map(String.init) ?? ""
        return isLocalAddress(address: address, ownAddresses: Device.ownAddresses())
    }

    // MARK: Bytes in and out

    private func receive(on s: NWConnection) {
        s.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, done, error in
            guard let self, s === socket else { return }
            if let data, !data.isEmpty { handle(link.receive(bytes: data)) }
            if done || error != nil { hungUp() } else if socket != nil { receive(on: s) }
        }
    }

    private func handle(_ news: LinkNews) {
        // Write first: it may carry the sealed name, which must go before anything we send.
        if !news.write.isEmpty { write(news.write) }
        if let key = news.pairedKey, let c = current {
            Keychain.save(key, for: c.name)
            Shared.defaultComputer = c.name // a newly paired computer becomes the default
        }
        if news.opened, let c = current {
            status = .connected(c.name)
            startPings()
        }
        if news.pong, let sent = pingSentAt { roundTripMS = Date().timeIntervalSince(sent) * 1000 }
        if let ending = news.ended { end(ending) }
    }

    /// Sends one event: sealed by the core, or dropped if not connected or paused.
    func send(_ event: Event) {
        guard !paused else { return }
        if bluetooth.isOn { return bluetooth.send(event) }
        if let bytes = link.send(event: event) { write(bytes) }
    }

    private func write(_ data: Data) {
        socket?.send(content: data, completion: .idempotent)
    }

    private func startPings() {
        pingTimer?.invalidate()
        pingTimer = Timer.scheduledTimer(withTimeInterval: 1, repeats: true) { [weak self] _ in
            guard let self, let bytes = link.ping() else { return }
            pingSentAt = Date()
            write(bytes)
        }
    }

    // MARK: Endings

    /// The socket closed: the core knows what we were waiting for, so it can say why.
    private func hungUp() {
        guard socket != nil else { return }
        end(link.hungUp())
    }

    private func end(_ ending: Ending) {
        if ending.forgetKey, let c = current { Keychain.forget(c.name) }
        disconnect()
        status = .failed(ending.message)
    }

    private func fail(_ message: String) {
        disconnect()
        status = .failed(message)
    }
}
