// DuoKeysTests.swift: layout, input modes, key codes, the wire format and pairing.

import Testing
import CoreGraphics
import Foundation
@testable import UnfoldPlayground

struct DuoKeysLayoutTests {
    /// No two keys overlap, and every key is on screen and below the top bar.
    func checkFits(_ l: KeyboardLayout, in bounds: CGRect) {
        for (i, a) in l.keys.enumerated() {
            #expect(bounds.contains(a.rect), "\(a.key) off screen")
            #expect(a.rect.minY >= l.topBar.maxY)
            for b in l.keys[(i + 1)...] { #expect(!a.rect.intersects(b.rect), "\(a.key) overlaps \(b.key)") }
        }
        #expect(Set(l.keys.map(\.key)) == KeyTable.allKeys)
    }

    @Test func duoFlatSplitsAcrossTheHinge() {
        // A Duo laid flat: two panels side by side, the hinge between them.
        let bounds = CGRect(x: 0, y: 0, width: 860, height: 420)
        let hinge = CGRect(x: 418, y: 0, width: 24, height: 420)
        let l = KeyboardLayout.compute(bounds: bounds, hinge: hinge, device: .duo, pointsPerMM: 6)
        checkFits(l, in: bounds)
        #expect(l.keys.filter { $0.half == .left }.allSatisfy { $0.rect.maxX <= hinge.minX })
        #expect(l.keys.filter { $0.half == .right }.allSatisfy { $0.rect.minX >= hinge.maxX })
        #expect(l.zone(at: CGPoint(x: 430, y: 300)) == .hinge)
        // Bigger than the iOS keyboard's keys (about 6 mm wide), never past 19 mm.
        #expect(l.pitch > 40 && l.pitch / 6 <= 19 + 1e-9)
    }

    @Test func slabLandscapeIsAFullWidthSplitWithAStrip() {
        let bounds = CGRect(x: 0, y: 0, width: 874, height: 402)
        let l = KeyboardLayout.compute(bounds: bounds, hinge: nil, device: .phone, pointsPerMM: 6)
        checkFits(l, in: bounds)
        let strip = try! #require(l.strip)
        #expect(l.zone(at: CGPoint(x: strip.midX, y: strip.midY)) == .strip)
        #expect(l.keys.allSatisfy { !$0.rect.intersects(strip) })
        #expect(l.dock == nil)
    }

    @Test func oneHandedPortraitDocksAndLeavesATrackpad() {
        let bounds = CGRect(x: 0, y: 0, width: 402, height: 874)
        for dock in KeyDock.allCases {
            let l = KeyboardLayout.compute(bounds: bounds, hinge: nil, device: .phone, pointsPerMM: 6, dock: dock)
            checkFits(l, in: bounds)
            #expect(l.dock == dock)
            let track = try! #require(l.trackArea)
            #expect(track.width >= bounds.width * 0.25 - 1e-6)
            #expect(l.keys.allSatisfy { !$0.rect.intersects(track) })
            // The trackpad is on the far side from the dock.
            #expect(dock == .left ? track.minX > bounds.midX : track.maxX < bounds.midX)
            // Taller keys than wide.
            let q = l.keys.first { $0.key == .q }!
            #expect(q.rect.height > q.rect.width)
        }
    }

    @Test func closedDuoOuterScreenIsOneBigBlock() {
        // The closed Duo's outer screen, held sideways (a guess at its size until measured).
        for bounds in [CGRect(x: 0, y: 0, width: 780, height: 360), CGRect(x: 0, y: 0, width: 700, height: 420)] {
            let l = KeyboardLayout.compute(bounds: bounds, hinge: nil, device: .duoClosed, pointsPerMM: 6)
            for (i, a) in l.keys.enumerated() {
                #expect(bounds.contains(a.rect) && a.rect.minY >= l.topBar.maxY)
                for b in l.keys[(i + 1)...] { #expect(!a.rect.intersects(b.rect)) }
            }
            #expect(Set(l.keys.map(\.key)) == (l.compact ? KeyTable.compactKeys : KeyTable.closedKeys))
            // One unsplit block: no strip, no hinge; the halves touch.
            #expect(l.strip == nil && l.hinge == nil)
            // Keys as big as the width allows (12 columns across, margins aside).
            #expect(l.pitch >= (bounds.width - 16) / 12 - 1e-6 || l.compact)
            #expect(l.pitch / 6 >= 9)
            // The trackpad strip along the top.
            let t = try! #require(l.trackArea)
            #expect(t.minY == l.topBar.maxY && t.height >= 28)
        }
        // A short screen drops the number row to grow the keys, and keeps backspace and 123.
        let short = KeyboardLayout.compute(bounds: CGRect(x: 0, y: 0, width: 900, height: 330), hinge: nil, device: .duoClosed, pointsPerMM: 6)
        #expect(short.compact && short.keys.contains { $0.key == .num } && short.keys.contains { $0.key == .backspace })
    }

    @Test func aClosedHingePicksTheClosedBoard() {
        let closed = DuoKeysDevice.reading(hasHinge: true, isClosed: true)
        let open = DuoKeysDevice.reading(hasHinge: true, isClosed: false)
        let slab = DuoKeysDevice.reading(hasHinge: false, isClosed: true)
        #expect(DeviceClass.pick(isPad: false, hasDivision: false, host: closed) == .duoClosed)
        #expect(DeviceClass.pick(isPad: false, hasDivision: true, host: open) == .duo)
        #expect(DeviceClass.pick(isPad: false, hasDivision: false, host: open) == .phone)
        #expect(DeviceClass.pick(isPad: false, hasDivision: false, host: slab) == .phone)
        #expect(DeviceClass.pick(isPad: true, hasDivision: false, host: closed) == .pad)
        #expect(DeviceClass.pick(isPad: false, hasDivision: false, host: DuoKeysDevice()) == .phone)
        // And that choice lays out the closed board: one block, no hinge, no strip.
        let l = KeyboardLayout.compute(bounds: CGRect(x: 0, y: 0, width: 780, height: 360), hinge: nil,
                                       device: DeviceClass.pick(isPad: false, hasDivision: false, host: closed), pointsPerMM: 6)
        #expect(l.hinge == nil && l.strip == nil && l.trackArea != nil)
    }

    @Test func iPadSizesFit() {
        let land = CGRect(x: 0, y: 0, width: 1376, height: 1032), port = CGRect(x: 0, y: 0, width: 1032, height: 1376)
        for split in [true, false] {
            checkFits(KeyboardLayout.compute(bounds: land, hinge: nil, device: .pad, split: split, pointsPerMM: 10), in: land)
        }
        checkFits(KeyboardLayout.compute(bounds: port, hinge: nil, device: .pad, pointsPerMM: 10), in: port)
        checkFits(KeyboardLayout.compute(bounds: port, hinge: nil, device: .pad, pointsPerMM: 10, oneHandedOnPad: true), in: port)
        // Pitch capped at 19 mm.
        #expect(KeyboardLayout.compute(bounds: land, hinge: nil, device: .pad, pointsPerMM: 10).pitch <= 190 + 1e-9)
    }
}

struct DuoKeysInputTests {
    typealias S = KeysInput

    func run(_ s: inout S, _ e: KeysEvent) -> [KeysOutput] {
        let (n, o) = S.reduce(s, e); s = n; return o
    }
    func sent(_ o: [KeysOutput]) -> [InputEvent] { o.compactMap { if case .send(let e) = $0 { e } else { nil } } }

    @Test func keysGoDownAndUpWithModifiersAndRollover() {
        var s = S()
        #expect(sent(run(&s, .touch(id: 1, phase: .began, at: .zero, time: 0, zone: .key(.shift)))) == [.keyDown(usage: 0xE1, mods: [.shift])])
        #expect(sent(run(&s, .touch(id: 2, phase: .began, at: .zero, time: 0.05, zone: .key(.a)))) == [.keyDown(usage: 0x04, mods: [.shift])])
        #expect(sent(run(&s, .touch(id: 3, phase: .began, at: .zero, time: 0.06, zone: .key(.s)))) == [.keyDown(usage: 0x16, mods: [.shift])])
        #expect(s.pressed == [.shift, .a, .s])
        #expect(sent(run(&s, .touch(id: 1, phase: .ended, at: .zero, time: 0.5, zone: .key(.shift)))) == [.keyUp(usage: 0xE1, mods: [])])
        #expect(sent(run(&s, .touch(id: 2, phase: .ended, at: .zero, time: 0.5, zone: .key(.a)))) == [.keyUp(usage: 0x04, mods: [])])
    }

    @Test func shiftDoubleTapLocksCapsAndHeldKeysRepeat() {
        var s = S()
        for t in [0.0, 0.2] {
            _ = run(&s, .touch(id: 1, phase: .began, at: .zero, time: t, zone: .key(.shift)))
            _ = run(&s, .touch(id: 1, phase: .ended, at: .zero, time: t + 0.05, zone: .key(.shift)))
        }
        #expect(s.capsLock && s.modifiers.contains(.shift))
        _ = run(&s, .touch(id: 2, phase: .began, at: .zero, time: 1, zone: .key(.j)))
        #expect(sent(run(&s, .tick(1.2))).isEmpty)
        #expect(sent(run(&s, .tick(1.5))) == [.keyDown(usage: 0x0D, mods: [.shift])])
    }

    @Test func dragInAGapBecomesTrackpadThenRevertsWhenIdle() {
        var s = S()
        _ = run(&s, .touch(id: 1, phase: .began, at: CGPoint(x: 100, y: 100), time: 0, zone: .gap(nearest: nil)))
        // Under the threshold: still keys.
        #expect(sent(run(&s, .touch(id: 1, phase: .moved, at: CGPoint(x: 104, y: 100), time: 0.02, zone: .gap(nearest: nil)))).isEmpty)
        #expect(s.mode == .keyboard)
        let o = sent(run(&s, .touch(id: 1, phase: .moved, at: CGPoint(x: 112, y: 100), time: 0.04, zone: .gap(nearest: nil))))
        #expect(s.mode == .trackpad)
        if case .move(let dx, _)? = o.first { #expect(dx > 0) } else { Issue.record("no move") }
        // Key taps are ignored while it is a trackpad: a touch on a key is a pointer finger.
        _ = run(&s, .touch(id: 1, phase: .ended, at: CGPoint(x: 112, y: 100), time: 0.1, zone: .gap(nearest: nil)))
        let tapOnKey = sent(run(&s, .touch(id: 2, phase: .began, at: .zero, time: 0.2, zone: .key(.f))))
        #expect(!tapOnKey.contains { if case .keyDown = $0 { true } else { false } })
        _ = run(&s, .touch(id: 2, phase: .ended, at: .zero, time: 0.25, zone: .key(.f)))
        // Idle past the delay (0.8 s from the last trackpad touch): back to keys.
        _ = run(&s, .tick(0.9))
        #expect(s.mode == .trackpad)
        _ = run(&s, .tick(1.1))
        #expect(s.mode == .keyboard)
    }

    @Test func manualTrackpadStaysAndTapsClick() {
        var s = S()
        _ = run(&s, .chooseMode(.trackpad))
        _ = run(&s, .tick(10))
        #expect(s.mode == .trackpad)
        // One-finger tap: left click. Two-finger tap: right click.
        _ = run(&s, .touch(id: 1, phase: .began, at: .zero, time: 11, zone: .key(.k)))
        #expect(sent(run(&s, .touch(id: 1, phase: .ended, at: .zero, time: 11.1, zone: .key(.k)))) == [.button(.left, down: true), .button(.left, down: false)])
        _ = run(&s, .touch(id: 2, phase: .began, at: .zero, time: 12, zone: .trackArea))
        _ = run(&s, .touch(id: 3, phase: .began, at: CGPoint(x: 40, y: 0), time: 12.01, zone: .trackArea))
        #expect(sent(run(&s, .touch(id: 2, phase: .ended, at: .zero, time: 12.1, zone: .trackArea))).isEmpty)
        #expect(sent(run(&s, .touch(id: 3, phase: .ended, at: CGPoint(x: 40, y: 0), time: 12.12, zone: .trackArea))) == [.button(.right, down: true), .button(.right, down: false)])
        _ = run(&s, .chooseMode(.keyboard))
        #expect(s.mode == .keyboard)
    }

    @Test func twoFingersDraggingOnKeysStartTheTrackpad() {
        var s = S()
        _ = run(&s, .touch(id: 1, phase: .began, at: CGPoint(x: 100, y: 100), time: 0, zone: .key(.f)))
        _ = run(&s, .touch(id: 2, phase: .began, at: CGPoint(x: 160, y: 100), time: 0.01, zone: .key(.j)))
        _ = run(&s, .touch(id: 1, phase: .moved, at: CGPoint(x: 100, y: 120), time: 0.05, zone: .key(.f)))
        #expect(s.mode == .keyboard)
        let o = sent(run(&s, .touch(id: 2, phase: .moved, at: CGPoint(x: 160, y: 120), time: 0.06, zone: .key(.j))))
        #expect(s.mode == .trackpad)
        // Both keys are let go.
        #expect(o.contains(.keyUp(usage: 0x09, mods: [])) && o.contains(.keyUp(usage: 0x0D, mods: [])))
        // One finger sliding on a key stays a key press.
        var k = S()
        _ = run(&k, .touch(id: 1, phase: .began, at: .zero, time: 0, zone: .key(.a)))
        _ = run(&k, .touch(id: 1, phase: .moved, at: CGPoint(x: 0, y: 40), time: 0.1, zone: .key(.a)))
        #expect(k.mode == .keyboard && k.pressed == [.a])
    }

    @Test func the123LayerTypesDigits() {
        var s = S()
        _ = run(&s, .touch(id: 1, phase: .began, at: .zero, time: 0, zone: .key(.num)))
        _ = run(&s, .touch(id: 1, phase: .ended, at: .zero, time: 0.05, zone: .key(.num)))
        #expect(sent(run(&s, .touch(id: 2, phase: .began, at: .zero, time: 0.1, zone: .key(.w)))) == [.keyDown(usage: 0x1F, mods: [])])
    }

    @Test func clickButtonDragSelects() {
        var s = S()
        #expect(sent(run(&s, .touch(id: 1, phase: .began, at: .zero, time: 0, zone: .leftClick))) == [.button(.left, down: true)])
        #expect(sent(run(&s, .touch(id: 1, phase: .moved, at: CGPoint(x: 0, y: 20), time: 0.1, zone: .leftClick))).count == 1)
        #expect(s.mode == .trackpad)
        #expect(sent(run(&s, .touch(id: 1, phase: .ended, at: CGPoint(x: 0, y: 20), time: 0.2, zone: .leftClick))) == [.button(.left, down: false)])
    }
}

struct DuoKeysWireTests {
    @Test func everyKeyMapsToHIDAndToTheMac() {
        for k in KeyTable.allKeys where k != .sym {
            let u = try! #require(k.hidUsage, "\(k)")
            #expect(MacKeyCodes.code(forUsage: u) != nil, "\(k)")
            #expect(KeyID.byUsage[u] == k)
        }
        for k in KeyTable.allKeys { if let s = k.symbol { #expect(s.hidUsage.flatMap(MacKeyCodes.code(forUsage:)) != nil) } }
    }

    @Test func eventsRoundTripAndJunkIsRejected() {
        let all: [InputEvent] = [.keyDown(usage: 0x04, mods: [.shift, .command]), .keyUp(usage: 0xE3, mods: []),
                                 .move(dx: -3.5, dy: 12.25), .button(.right, down: true), .scroll(dx: 0, dy: -40), .ping]
        for e in all { #expect(InputEvent.decode(e.encoded()) == e) }
        #expect(InputEvent.decode(Data([9])) == nil)
        #expect(InputEvent.decode(Data([1, 0])) == nil)
        #expect(InputEvent.decode(InputEvent.ping.encoded() + Data([0])) == nil)
    }

    @Test func framesSplitAcrossArbitraryChunks() {
        let frames = [Frame(kind: .hello, body: Data(repeating: 7, count: 20)), Frame(kind: .sealed, body: Data([1, 2, 3]))]
        let bytes = frames.map { $0.encoded() }.reduce(Data(), +)
        var buffer = Data(), got: [Frame] = []
        for b in bytes { let (f, rest) = Frame.split(buffer + Data([b])); got += f; buffer = rest }
        #expect(got == frames && buffer.isEmpty)
    }

    @Test func bridgeReportsMatchTheSpec() {
        #expect(BridgeReport.encode(.keyDown(usage: 0x04, mods: [.shift])) == Data([0x01, 0x04, 0x02]))
        #expect(BridgeReport.encode(.move(dx: -2, dy: 300)) == Data([0x03, 0xFE, 0xFF, 0x2C, 0x01]))
        #expect(BridgeReport.encode(.button(.right, down: true)) == Data([0x04, 1, 1]))
        #expect(BridgeReport.encode(.ping) == Data([0x06]))
    }

    @Test func pairingAcceptsTheRightCodeAndRejectsAWrongOne() {
        let c = Pairing.nonce(), s = Pairing.nonce()
        let phone = Pairing.key(code: "123456", client: c, server: s)
        let proof = Pairing.proof(phone, role: .phone, client: c, server: s)
        #expect(Pairing.verify(proof, key: Pairing.key(code: "123456", client: c, server: s), role: .phone, client: c, server: s))
        #expect(!Pairing.verify(proof, key: Pairing.key(code: "123457", client: c, server: s), role: .phone, client: c, server: s))
        // The Mac can't pass the phone's proof off as its own.
        #expect(!Pairing.verify(proof, key: phone, role: .mac, client: c, server: s))
        #expect(Pairing.isWellFormed("004211") && !Pairing.isWellFormed("12345") && !Pairing.isWellFormed("12a456"))
    }

    @Test func sealedEventsOpenOnlyWithTheKeyAndOnlyOnce() {
        let c = Pairing.nonce(), s = Pairing.nonce()
        let phone = SecureChannel(key: Pairing.key(code: "654321", client: c, server: s))
        let mac = SecureChannel(key: Pairing.key(code: "654321", client: c, server: s))
        let wrong = SecureChannel(key: Pairing.key(code: "000000", client: c, server: s))
        let (p1, d1) = phone.seal(.keyDown(usage: 0x04, mods: []))!
        let (_, d2) = p1.seal(.move(dx: 1, dy: 2))!
        #expect(wrong.open(d1) == nil)
        let (m1, e1) = mac.open(d1)!
        #expect(e1 == .keyDown(usage: 0x04, mods: []))
        #expect(m1.open(d1) == nil)                       // a replay is dropped
        #expect(m1.open(d2)?.1 == .move(dx: 1, dy: 2))
        var tampered = d2; tampered[tampered.count - 1] ^= 1
        #expect(m1.open(tampered) == nil)
    }
}

/// The privacy guarantees in Docs/DUOKEYS_PRIVACY.md, checked.
@Suite struct DuoKeysPrivacyTests {
    @Test func onlyLocalAddressesAreAccepted() {
        for a in ["192.168.1.20", "10.0.0.5", "172.20.1.1", "169.254.3.4", "127.0.0.1", "fe80::1%en0", "fd12:3456::1", "::1", "::ffff:192.168.0.9"] {
            #expect(LocalNetwork.isLocal(a), "\(a)")
        }
        for a in ["8.8.8.8", "172.32.0.1", "17.253.144.10", "2001:4860:4860::8888", "::ffff:8.8.8.8", "example.com", ""] {
            #expect(!LocalNetwork.isLocal(a), "\(a)")
        }
    }

    @Test func logsNeverNameAKeyOrAPosition() {
        let events: [InputEvent] = [.keyDown(usage: 0x04, mods: [.shift]), .keyUp(usage: 0x04, mods: []),
                                    .move(dx: 123, dy: -45), .scroll(dx: 0, dy: 9), .button(.left, down: true), .ping]
        for e in events {
            let line = Redact.kind(e)
            #expect(["key", "pointer", "scroll", "button", "ping"].contains(line))
            DuoKeysLog.note(e, side: "test")
        }
        // The running summary is kinds and counts only: no usage codes, letters or coordinates.
        let s = DuoKeysLog.summary
        for leak in ["0x04", "a", "123", "-45", "shift"] where leak != "a" { #expect(!s.contains(leak)) }
        #expect(s.allSatisfy { $0.isNumber || $0.isLetter || $0 == " " || $0 == "," })
    }

    @Test func nothingStoredHoldsEventData() {
        // Everything Duo Keys writes to UserDefaults is a known setting or a pairing code.
        let ours = UserDefaults.standard.dictionaryRepresentation().keys.filter { $0.hasPrefix("duoKeys.") }
        for k in ours { #expect(DuoKeysStore.isAllowed(k), "\(k)") }
        // And no file in the app's own folders mentions an event.
        let fm = FileManager.default
        for dir in [fm.urls(for: .documentDirectory, in: .userDomainMask), fm.urls(for: .cachesDirectory, in: .userDomainMask)].flatMap({ $0 }) {
            let files = (fm.enumerator(at: dir, includingPropertiesForKeys: nil)?.allObjects as? [URL]) ?? []
            #expect(!files.contains { $0.lastPathComponent.lowercased().contains("duokeys") })
        }
    }

    @Test func anUnpairedPeerCantReadOrForgeEvents() throws {
        let a = Pairing.nonce(), b = Pairing.nonce()
        let right = Pairing.key(code: "123456", client: a, server: b)
        let wrong = Pairing.key(code: "654321", client: a, server: b)
        // A proof made without the code is refused.
        #expect(!Pairing.verify(Pairing.proof(wrong, role: .phone, client: a, server: b), key: right, role: .phone, client: a, server: b))
        // A sealed event can't be opened with the wrong key.
        let (_, sealed) = try #require(SecureChannel(key: right).seal(.keyDown(usage: 0x04, mods: [])))
        #expect(SecureChannel(key: wrong).open(sealed) == nil)
    }
}

@Suite struct DuoKeysAddressTests {
    @Test func addressesParse() {
        #expect(NetworkTransport.parse("192.168.1.20:57007").map { "\($0.0) \($0.1.rawValue)" } == "192.168.1.20 57007")
        #expect(NetworkTransport.parse(" [fe80::1]:80 ").map { "\($0.0) \($0.1.rawValue)" } == "fe80::1 80")
        #expect(NetworkTransport.parse("192.168.1.20") == nil)
        #expect(NetworkTransport.parse("fe80::1:80") == nil)
        #expect(NetworkTransport.parse(":80") == nil)
    }

    @Test func publicIPv6CountsOnlyOnOurOwnSubnet() {
        #expect(LocalNetwork.prefix64("2601:646:8a00:12::5") == "2601:646:8a00:12")
        #expect(LocalNetwork.prefix64("2601:646:8a00:0012:abcd::1%en0") == "2601:646:8a00:12")
        #expect(LocalNetwork.prefix64("10.0.0.1") == nil)
        let ours: Set<String> = ["2601:646:8a00:12"]
        #expect(LocalNetwork.isLocal("2601:646:8a00:12:1::9", onLinkPrefixes: ours))
        #expect(!LocalNetwork.isLocal("2601:646:8a00:13::9", onLinkPrefixes: ours))
        #expect(!LocalNetwork.isLocal("2001:4860:4860::8888", onLinkPrefixes: ours))
        #expect(LocalNetwork.isLocal("192.168.0.4", onLinkPrefixes: []))
    }
}

@Suite struct DuoKeysTopBarAndRowsTests {
    @Test func everyRowEndsFlush() {
        for table in [KeyTable.left, KeyTable.right, KeyTable.closedRight, KeyTable.compactLeft, KeyTable.compactRight] {
            for row in table {
                let end = row.map { $0.col + $0.width }.max() ?? 0
                #expect(end == KeyTable.columns, "\(row.map(\.key))")
                // And no gaps: the full-height keys tile the row.
                let filled = row.filter { [0, 1, 3].contains($0.part) }.map(\.width).reduce(0, +)
                #expect(filled == KeyTable.columns, "\(row.map(\.key))")
            }
        }
        // Space is the same width on both halves of the full board.
        let spaces = (KeyTable.left + KeyTable.right).flatMap { $0 }.filter { $0.key == .space }.map(\.width)
        #expect(spaces == [3, 3])
    }

    @Test func topBarNeverOverlapsAndKeepsOutOfTheCutout() {
        // Folded Duo outer screen, open Duo panel pair, slab landscape, slab portrait, iPad.
        let widths: [CGFloat] = [360, 375, 420, 600, 700, 780, 860, 874, 1180]
        let cutout = CGRect(x: 0, y: 0, width: 44, height: 44)
        for w in widths {
            for (avoid, close, dock) in [([CGRect](), true, false), ([cutout], true, true), ([cutout], false, false)] {
                let bar = CGRect(x: 0, y: 0, width: w, height: KeyboardLayout.topBarHeight)
                let t = TopBar.lay(bar, avoid: avoid, centreX: w / 2, showsClose: close, hasDock: dock)
                let all = t.all
                for (i, a) in all.enumerated() {
                    #expect(bar.contains(a), "w \(w): \(a) outside")
                    for c in avoid { #expect(!a.intersects(c), "w \(w): \(a) in the cutout") }
                    for b in all[(i + 1)...] { #expect(!a.intersects(b), "w \(w): \(a) overlaps \(b)") }
                }
            }
        }
    }
}

@Suite struct DuoKeysResizeTests {
    let slab = CGRect(x: 0, y: 0, width: 874, height: 402)

    @Test func biggerSizeMeansBiggerKeysAndRowsStayFlush() {
        let small = KeyboardLayout.compute(bounds: slab, hinge: nil, device: .phone, keyboardFraction: 0.5, pointsPerMM: 4)
        let big = KeyboardLayout.compute(bounds: slab, hinge: nil, device: .phone, keyboardFraction: 0.85, pointsPerMM: 4)
        #expect(big.pitch > small.pitch)
        for l in [small, big] {
            // Each half's rows end at the same x (flush), on every row.
            for half in [KeyHalf.left, .right] {
                // (The stacked up/down arrows share a slot; their neighbour ends the row.)
                let keys = l.keys.filter { $0.half == half && $0.key != .up && $0.key != .down }
                let rowEnds = Dictionary(grouping: keys, by: { Int(($0.rect.minY / l.pitch).rounded()) })
                    .values.map { $0.map(\.rect.maxX).max()! }
                let rightmost = rowEnds.max()!
                for e in rowEnds { #expect(abs(e - rightmost) < 0.5) }
            }
            // And the trackpad gets the rest.
            #expect(l.trackArea!.maxY <= l.boardRectAll.minY + 1)
        }
    }

    @Test func sizesClampAndKeepTheMinimumKey() {
        let tiny = KeyboardLayout.compute(bounds: slab, hinge: nil, device: .phone, keyboardFraction: 0.05, pointsPerMM: 6)
        #expect(tiny.size == KeysPosture.slab.range.lowerBound)
        // 11 mm at 6 pt/mm is 66 pt: five rows of that don't fit in 402 pt, so the board takes 90%
        // of the space under the top bar rather than shrinking the keys further.
        #expect(tiny.boardRectAll.height >= (slab.height - KeyboardLayout.topBarHeight) * 0.8)
        let huge = KeyboardLayout.compute(bounds: slab, hinge: nil, device: .phone, keyboardFraction: 5, pointsPerMM: 6)
        #expect(huge.size == KeysPosture.slab.range.upperBound)
        #expect(KeysPosture.slab.snapped(0.74) == 0.75 && KeysPosture.slab.snapped(0.71) == 0.71)
    }

    @Test func oneHandedResizesTheWidth() {
        let upright = CGRect(x: 0, y: 0, width: 402, height: 874)
        let narrow = KeyboardLayout.compute(bounds: upright, hinge: nil, device: .phone, keyboardFraction: 0.65, dock: .right)
        let wide = KeyboardLayout.compute(bounds: upright, hinge: nil, device: .phone, keyboardFraction: 0.9, dock: .right)
        #expect(narrow.posture == .oneHanded && wide.boardRectAll.width > narrow.boardRectAll.width)
        // Dragging the grabber to the left widens a right-docked board.
        #expect(narrow.size(forHandleAt: CGPoint(x: 40, y: 400)) > narrow.size)
    }

    @Test func eachPostureKeepsItsOwnSize() throws {
        let d = try #require(UserDefaults(suiteName: "duoKeys.tests.\(UUID().uuidString)"))
        KeysPosture.slab.save(0.6, d)
        KeysPosture.duoClosed.save(0.8, d)
        #expect(KeysPosture.slab.load(d) == 0.6)
        #expect(KeysPosture.duoClosed.load(d) == 0.8)
        #expect(KeysPosture.oneHanded.load(d) == KeysPosture.oneHanded.defaultSize)
        KeysPosture.duoOpen.save(9, d)
        #expect(KeysPosture.duoOpen.load(d) == KeysPosture.duoOpen.range.upperBound)
        #expect(Set(KeysPosture.allCases.map(\.storageKey)).count == KeysPosture.allCases.count)
    }

    @Test func pointerAccelerationIsSmooth() {
        let t = KeysInput.Tuning()
        func gain(_ speed: CGFloat) -> CGFloat {
            guard case .move(let dx, _) = KeysInput.pointerMove(dx: speed / 120, dy: 0, dt: 1.0 / 120, tuning: t) else { return 0 }
            return CGFloat(dx) / (speed / 120)
        }
        // Slow: the base speed. Faster: more, rising steadily, never jumping.
        #expect(abs(gain(10) - t.pointerGain) < 0.05)
        var last = gain(10)
        for v in stride(from: 50, through: 5000, by: 50) {
            let g = gain(CGFloat(v))
            #expect(g >= last && g - last < 0.4)
            last = g
        }
        #expect(last <= t.pointerGain * (1 + 2.5 * t.acceleration) + 1e-3)
    }
}


@Suite struct DuoKeysCutoutTests {
    /// The closed Duo's outer screen, both ways round: a 40 pt camera hole in each corner in turn
    /// (landscape left puts it at one end, landscape right at the other).
    @Test(arguments: [CGSize(width: 780, height: 360), CGSize(width: 700, height: 420)])
    func closedDuoKeysAvoidACutoutInEveryCorner(size: CGSize) {
        let bounds = CGRect(origin: .zero, size: size)
        let hole: CGFloat = 40
        let corners = [CGPoint(x: 0, y: 0), CGPoint(x: size.width - hole, y: 0),
                       CGPoint(x: 0, y: size.height - hole), CGPoint(x: size.width - hole, y: size.height - hole)]
        for c in corners {
            let cut = CGRect(origin: c, size: CGSize(width: hole, height: hole))
            let l = KeyboardLayout.compute(bounds: bounds, hinge: nil, device: .duoClosed, pointsPerMM: 6, avoid: [cut])
            for k in l.keys { #expect(!k.rect.intersects(cut), "\(size) corner \(c): \(k.key)") }
            for r in l.bar.all { #expect(!r.intersects(cut), "\(size) corner \(c): top bar") }
            // Still the whole board, and keys of a usable size.
            #expect(Set(l.keys.map(\.key)) == (l.compact ? KeyTable.compactKeys : KeyTable.closedKeys))
            #expect(l.pitch >= 40)
        }
    }

    @Test(arguments: [CGSize(width: 900, height: 330), CGSize(width: 874, height: 402)])
    func closedArrowsRunDownTheRightEdge(size: CGSize) {
        let l = KeyboardLayout.compute(bounds: CGRect(origin: .zero, size: size), hinge: nil, device: .duoClosed, pointsPerMM: 6)
        let r = { (k: KeyID) in l.keys.first { $0.key == k }!.rect }
        // ↑ under backspace, ← → side by side under it, ↓ at the bottom, all in one column.
        #expect(abs(r(.up).midX - r(.backspace).midX) < 1 && r(.up).minY > r(.backspace).maxY)
        #expect(r(.left).maxX <= r(.right).minX && r(.left).minY > r(.up).maxY)
        #expect(abs(r(.down).midX - r(.up).midX) < 1 && r(.down).minY > r(.left).maxY)
        // The right space bar fills the rest of the bottom row.
        let spaces = l.keys.filter { $0.key == .space }.map(\.rect.width)
        #expect(spaces.max()! > spaces.min()! * 2)
    }
}

@Suite struct DuoKeysSymbolTests {
    /// What each key types on a US Mac keyboard, plain and with Shift.
    static func chars(_ k: KeyID) -> [String] {
        let plain: String? = k.rawValue.count == 1 ? k.rawValue : (k == .space ? " " : (k.legend.count == 1 && !"⌫⇧⌘⌥◀▼▶▲".contains(k.legend) ? k.legend : nil))
        var out: [String] = []
        if let p = plain { out.append(p); if p.first!.isLetter { out.append(p.uppercased()) } }
        if let s = k.shiftedLegend { out.append(s) }
        return out
    }

    @Test func everyPrintableASCIICharacterIsReachable() {
        var reach = Set<String>()
        for k in KeyTable.allKeys {
            reach.formUnion(Self.chars(k))
            if let s = k.symbol { reach.insert(k.symbolShift ? (s.shiftedLegend ?? s.legend) : s.legend); reach.formUnion(Self.chars(s)) }
        }
        let missing = (0x20...0x7E).map { String(UnicodeScalar(UInt8($0))) }.filter { !reach.contains($0) }
        #expect(missing.isEmpty, "missing: \(missing)")
    }

    @Test func symLayerShiftsWhereNeeded() {
        var s = KeysInput()
        _ = KeysInput.reduce(s, .touch(id: 1, phase: .began, at: .zero, time: 0, zone: .key(.sym))).0
        s = KeysInput.reduce(s, .touch(id: 1, phase: .began, at: .zero, time: 0, zone: .key(.sym))).0
        s = KeysInput.reduce(s, .touch(id: 1, phase: .ended, at: .zero, time: 0.05, zone: .key(.sym))).0
        let (_, out) = KeysInput.reduce(s, .touch(id: 2, phase: .began, at: .zero, time: 0.1, zone: .key(.l)))
        #expect(out.contains(.send(.keyDown(usage: 0x38, mods: [.shift]))))   // ?
    }
}
