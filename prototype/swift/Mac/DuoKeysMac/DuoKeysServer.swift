// DuoKeysServer.swift: the Mac's side of the link.
//
// Advertises `_dukeys._tcp` on the local network, shows a 6-digit pairing code, checks a
// phone's proof (Pairing.swift), and then opens its encrypted events and posts them
// (MacInput.swift). One phone at a time. Nothing is posted while paused, before pairing, or
// without the Accessibility permission. Five wrong codes in a row and the code changes.
//
// Layer: Shell (Network.framework). Map: Docs/ENGINE.md.
// Key types: DuoKeysServer.

import Foundation
import Network
import Observation

@Observable
final class DuoKeysServer {
    enum Status: Equatable {
        case starting, waiting, pairing(String), connected(String), failed(String)
        var text: String {
            switch self {
            case .starting: "Starting…"
            case .waiting: "Waiting for a phone"
            case .pairing(let n): "Pairing with \(n)…"
            case .connected(let n): "Connected: \(n)"
            case .failed(let why): why
            }
        }
    }

    private(set) var code = Pairing.newCode()
    private(set) var status: Status = .starting
    var paused = false
    /// "192.168.1.20:57007": where a phone can reach this Mac if Bonjour is blocked.
    private(set) var address = ""
    private(set) var trusted = MacInjector.isTrusted(prompt: false)

    @ObservationIgnored private var listener: NWListener?
    @ObservationIgnored private var conn: FramedConnection?
    @ObservationIgnored private var channel: SecureChannel?
    @ObservationIgnored private var nonces: (client: Data, server: Data)?
    @ObservationIgnored private var peerName = ""
    @ObservationIgnored private var failures = 0
    @ObservationIgnored private var input = MacInput.State(pointer: MacInjector.pointer)

    func start() {
        publisher = Timer.scheduledTimer(withTimeInterval: 0.5, repeats: true) { [weak self] _ in self?.publishCounters() }
        do {
            let l = try NWListener(using: FramedConnection.parameters)
            // Advertised on the local domain only.
            l.service = NWListener.Service(name: Host.current().localizedName ?? "Mac", type: Pairing.serviceType, domain: "local.")
            l.stateUpdateHandler = { [weak self] s in
                switch s {
                case .ready:
                    self?.status = .waiting
                    if let port = self?.listener?.port?.rawValue, let ip = LocalNetwork.ownAddresses().v4.first(where: { LocalNetwork.isLocal($0) }) {
                        self?.address = "\(ip):\(port)"
                    }
                case .failed(let e): self?.status = .failed("Network: \(e.localizedDescription)")
                default: break
                }
            }
            l.newConnectionHandler = { [weak self] c in self?.accept(c) }
            l.start(queue: .main)
            listener = l
        } catch {
            status = .failed("Couldn't listen: \(error.localizedDescription)")
        }
    }

    func refreshTrust(prompt: Bool = false) { trusted = MacInjector.isTrusted(prompt: prompt) }

    /// Privacy-safe counters for the menu: how many events arrived, were posted or were held
    /// back, and why the last one was held back. Counts only, never which keys.
    struct Counters: Equatable { var received = 0, posted = 0, held = 0; var lastHeld = ""; var perSecond = 0 }
    /// Shown in the menu; refreshed twice a second from `live` (so a moving pointer doesn't
    /// redraw the menu hundreds of times a second).
    private(set) var counters = Counters()
    @ObservationIgnored private var live = Counters()
    @ObservationIgnored private var lastPublished = (time: Date(), received: 0)
    @ObservationIgnored private var publisher: Timer?

    private func publishCounters() {
        let now = Date(), dt = now.timeIntervalSince(lastPublished.time)
        live.perSecond = dt > 0 ? Int(Double(live.received - lastPublished.received) / dt) : 0
        lastPublished = (now, live.received)
        if live != counters { counters = live }
    }

    /// Types "duo" right here, without the phone: tells a permission problem from a network one.
    func testType() {
        refreshTrust()
        guard trusted else { live.lastHeld = "Test: macOS won't let DuoKeys type (see above)"; publishCounters(); return }
        var s = MacInput.State(pointer: MacInjector.pointer)
        for usage: UInt16 in [0x07, 0x18, 0x12] {      // d, u, o
            for e in [InputEvent.keyDown(usage: usage, mods: []), .keyUp(usage: usage, mods: [])] {
                let (n, posts) = MacInput.plan(e, s, screen: MacInjector.screen)
                s = n
                posts.forEach(MacInjector.post)
            }
        }
        live.lastHeld = "Test: typed \"duo\""
        publishCounters()
    }

    func newCode() { code = Pairing.newCode(); failures = 0; disconnect() }

    func disconnect() {
        conn?.cancel(); conn = nil
        channel = nil; nonces = nil
        status = .waiting
    }

    private func accept(_ c: NWConnection) {
        // One phone at a time: a new one replaces the old.
        disconnect()
        let f = FramedConnection(c)
        f.onFrame = { [weak self, weak f] frame in
            guard let self, let f, self.conn === f else { return }
            self.handle(frame)
        }
        f.onState = { [weak self, weak f] s in
            guard let self, let f, self.conn === f else { return }
            // Refuse anyone who isn't on the local network as soon as they connect.
            if case .ready = s, !FramedConnection.isLocalPeer(f.connection) { self.disconnect(); return }
            if case .failed = s { self.disconnect() }
            if case .cancelled = s { self.conn = nil; self.channel = nil; self.status = .waiting }
        }
        conn = f
        f.start()
    }

    private func handle(_ frame: Frame) {
        switch frame.kind {
        case .hello where frame.body.count >= Pairing.nonceLength:
            let client = frame.body.prefix(Pairing.nonceLength)
            peerName = String(decoding: frame.body.dropFirst(Pairing.nonceLength), as: UTF8.self)
            let server = Pairing.nonce()
            nonces = (Data(client), server)
            status = .pairing(peerName)
            conn?.send(Frame(kind: .challenge, body: server))
        case .proof:
            guard let n = nonces else { return }
            let key = Pairing.key(code: code, client: n.client, server: n.server)
            guard Pairing.verify(frame.body, key: key, role: .phone, client: n.client, server: n.server) else {
                failures += 1
                conn?.send(Frame(kind: .rejected, body: Data("Wrong code. Check the code in the Mac's menu bar.".utf8)))
                if failures >= 5 { code = Pairing.newCode(); failures = 0 }
                // Let the "wrong code" message reach the phone before hanging up.
                let doomed = conn
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.4) { doomed?.cancel() }
                return
            }
            failures = 0
            channel = SecureChannel(key: key)
            input = MacInput.State(pointer: MacInjector.pointer)
            conn?.send(Frame(kind: .accepted, body: Pairing.proof(key, role: .mac, client: n.client, server: n.server)))
            status = .connected(peerName)
        case .sealed:
            // Never act on anything that isn't from the paired phone.
            guard let ch = channel, let (next, event) = ch.open(frame.body) else { return }
            channel = next
            if case .ping = event {
                // Echo it, so the phone can time the round trip.
                if let (n, data) = channel?.seal(.ping) { channel = n; conn?.send(Frame(kind: .sealed, body: data)) }
                return
            }
            live.received += 1
            // The permission can be granted (or revoked) while we run: check again rather than
            // trust a stale answer, so input starts the moment it's allowed.
            if !trusted { refreshTrust() }
            guard !paused, trusted else {
                live.held += 1
                live.lastHeld = paused ? "Paused" : "macOS isn't letting DuoKeys type yet"
                return
            }
            live.posted += 1
            DuoKeysLog.note(event, side: "mac")
            if case .move = event {} else { input.pointer = MacInjector.pointer }   // follow a mouse moved meanwhile
            let (s, posts) = MacInput.plan(event, input, screen: MacInjector.screen)
            input = s
            posts.forEach(MacInjector.post)
        default: break
        }
    }
}
