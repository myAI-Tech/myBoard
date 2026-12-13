// MacInput.swift: turning Duo Keys events into real key presses and mouse moves on the Mac.
//
// Core: `MacInput.plan(event, state)` decides what to post (a pure function: which virtual key,
// which flags, where the pointer goes, whether it is a drag). Shell: `MacInjector.post` posts
// those with CGEvent. Posting needs the user's permission (System Settings › Privacy &
// Security › Accessibility). We ask only for the right to *post* events
// (CGPreflightPostEventAccess / CGRequestPostEventAccess), which works inside the App Sandbox;
// the app never reads other apps' input, so it needs no Input Monitoring.
//
// Layer: Core + Shell (CoreGraphics). Map: Docs/ENGINE.md.
// Key types: MacInput, MacInjector.

import AppKit
import CoreGraphics

/// What to post, as plain values.
enum MacPost: Equatable {
    case key(code: UInt16, down: Bool, flags: UInt64)
    case mouseMove(to: CGPoint, dragging: MouseButton?)
    case mouseButton(MouseButton, down: Bool, at: CGPoint)
    case scroll(dx: Int32, dy: Int32)
}

enum MacInput {
    /// The pointer and the buttons held, as the plan goes along.
    struct State: Equatable {
        var pointer: CGPoint
        var held: Set<UInt8> = []
    }

    static func flags(_ m: Modifiers) -> UInt64 {
        var f: CGEventFlags = []
        if m.contains(.control) { f.insert(.maskControl) }
        if m.contains(.shift) { f.insert(.maskShift) }
        if m.contains(.option) { f.insert(.maskAlternate) }
        if m.contains(.command) { f.insert(.maskCommand) }
        return f.rawValue
    }

    /// What one event means on this Mac. `screen` bounds the pointer.
    static func plan(_ e: InputEvent, _ s: State, screen: CGRect) -> (State, [MacPost]) {
        var s = s
        switch e {
        case .keyDown(let u, let m), .keyUp(let u, let m):
            guard let code = MacKeyCodes.code(forUsage: u) else { return (s, []) }
            let down: Bool
            if case .keyDown = e { down = true } else { down = false }
            return (s, [.key(code: code, down: down, flags: flags(m))])
        case .move(let dx, let dy):
            let p = CGPoint(x: (s.pointer.x + CGFloat(dx)).clamped(screen.minX, screen.maxX - 1),
                            y: (s.pointer.y + CGFloat(dy)).clamped(screen.minY, screen.maxY - 1))
            s.pointer = p
            let drag: MouseButton? = s.held.contains(MouseButton.left.rawValue) ? .left : (s.held.contains(MouseButton.right.rawValue) ? .right : nil)
            return (s, [.mouseMove(to: p, dragging: drag)])
        case .button(let b, let down):
            if down { s.held.insert(b.rawValue) } else { s.held.remove(b.rawValue) }
            return (s, [.mouseButton(b, down: down, at: s.pointer)])
        case .scroll(let dx, let dy):
            return (s, [.scroll(dx: Int32(dx.rounded()), dy: Int32(dy.rounded()))])
        case .ping:
            return (s, [])
        }
    }
}

extension CGFloat {
    func clamped(_ lo: CGFloat, _ hi: CGFloat) -> CGFloat { Swift.min(Swift.max(self, lo), hi) }
}

/// Posts planned events. Never called while paused or unpaired (the server checks).
enum MacInjector {
    /// Whether this app may post input; `prompt` asks the system to show its request (once;
    /// after a denial only System Settings can change it).
    static func isTrusted(prompt: Bool) -> Bool {
        if CGPreflightPostEventAccess() { return true }
        return prompt ? CGRequestPostEventAccess() : false
    }

    static func openAccessibilitySettings() {
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }

    /// Where the pointer is now (CGEvent's top-left-origin coordinates).
    static var pointer: CGPoint { CGEvent(source: nil)?.location ?? .zero }

    /// The main display's bounds, in the same coordinates.
    static var screen: CGRect { CGDisplayBounds(CGMainDisplayID()) }

    static func post(_ p: MacPost) {
        let src = CGEventSource(stateID: .hidSystemState)
        switch p {
        case .key(let code, let down, let flags):
            let e = CGEvent(keyboardEventSource: src, virtualKey: code, keyDown: down)
            e?.flags = CGEventFlags(rawValue: flags)
            e?.post(tap: .cghidEventTap)
        case .mouseMove(let to, let drag):
            let type: CGEventType = drag == .left ? .leftMouseDragged : (drag == .right ? .rightMouseDragged : .mouseMoved)
            CGEvent(mouseEventSource: src, mouseType: type, mouseCursorPosition: to, mouseButton: drag == .right ? .right : .left)?
                .post(tap: .cghidEventTap)
        case .mouseButton(let b, let down, let at):
            let type: CGEventType = b == .left ? (down ? .leftMouseDown : .leftMouseUp) : (down ? .rightMouseDown : .rightMouseUp)
            CGEvent(mouseEventSource: src, mouseType: type, mouseCursorPosition: at, mouseButton: b == .left ? .left : .right)?
                .post(tap: .cghidEventTap)
        case .scroll(let dx, let dy):
            CGEvent(scrollWheelEvent2Source: src, units: .pixel, wheelCount: 2, wheel1: dy, wheel2: dx, wheel3: 0)?
                .post(tap: .cghidEventTap)
        }
    }
}
