// FramedConnection.swift: a TCP connection that speaks in frames (Wire.swift). Both ends use it.
//
// Network.framework hands bytes over in whatever pieces arrive; this keeps the leftovers and
// calls `onFrame` once per whole frame, on the main queue. Nagle's algorithm is off (TCP no
// delay) so each small event leaves at once.
//
// Layer: Shell (Network.framework). Map: Docs/ENGINE.md.
// Key types: FramedConnection.

import Foundation
import Network

final class FramedConnection {
    let connection: NWConnection
    var onFrame: ((Frame) -> Void)?
    var onState: ((NWConnection.State) -> Void)?
    private var buffer = Data()

    /// TCP with no delay: what both ends connect and listen with.
    static var parameters: NWParameters {
        let tcp = NWProtocolTCP.Options()
        tcp.noDelay = true
        tcp.connectionTimeout = 5
        let p = NWParameters(tls: nil, tcp: tcp)
        p.includePeerToPeer = true
        // Local network only: never over cellular (which can only reach the internet).
        p.prohibitedInterfaceTypes = [.cellular]
        return p
    }

    /// The peer's address, once connected, if it is on the local network; nil otherwise.
    /// Both ends drop any connection whose peer isn't local (`LocalNetwork.isLocal`).
    static func isLocalPeer(_ c: NWConnection) -> Bool {
        let endpoint = c.currentPath?.remoteEndpoint ?? c.endpoint
        switch endpoint {
        case .hostPort(let host, _):
            switch host {
            case .ipv4(let a): return LocalNetwork.isLocal("\(a)")
            case .ipv6(let a): return LocalNetwork.isLocal("\(a)", onLinkPrefixes: LocalNetwork.ownAddresses().v6Prefixes)
            case .name(let n, _): return n.hasSuffix(".local") || n.hasSuffix(".local.")
            @unknown default: return false
            }
        case .service(_, _, let domain, _):
            // A Bonjour service found on the local domain.
            return domain == "local." || domain == "local"
        default: return false
        }
    }

    init(_ connection: NWConnection) { self.connection = connection }

    func start() {
        connection.stateUpdateHandler = { [weak self] s in self?.onState?(s) }
        connection.start(queue: .main)
        receive()
    }

    func send(_ f: Frame) { connection.send(content: f.encoded(), completion: .contentProcessed { _ in }) }

    func cancel() { connection.cancel() }

    private func receive() {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 64 * 1024) { [weak self] data, _, done, error in
            guard let self else { return }
            if let data, !data.isEmpty {
                let (frames, rest) = Frame.split(self.buffer + data)
                self.buffer = rest
                // A peer sending one huge never-ending frame is cut off.
                if self.buffer.count > 70_000 { self.cancel(); return }
                frames.forEach { self.onFrame?($0) }
            }
            if done || error != nil { self.cancel(); return }
            self.receive()
        }
    }
}
