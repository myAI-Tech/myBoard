// Keys.swift: every key Duo Keys can send, its USB HID usage code, its legend, and the Mac's
// virtual key code for it. Shared by the phone (which sends HID codes) and the Mac (which turns
// them back into key presses).
//
// HID usage codes are the USB standard's numbers for keys (page 0x07, "Keyboard/Keypad"): a
// neutral language both sides agree on, whatever the keyboard layout.
//
// Layer: Core (shared by the iOS app and the DuoKeys Mac app). Map: Docs/ENGINE.md.
// Key types: KeyID, Modifiers.

import Foundation

/// One key on the Duo Keys board.
enum KeyID: String, CaseIterable, Codable, Hashable {
    case esc, n1, n2, n3, n4, n5, n6, n7, n8, n9, n0, backspace
    case q, w, e, r, t, y, u, i, o, p
    case tab, a, s, d, f, g, h, j, k, l, sym
    case shift, z, x, c, v, b, n, m, enter
    case ctrl, cmd, alt, space, altRight, left, down, right, up
    // The symbol layer (Sym): punctuation reached through letter keys.
    case grave, minus, equal, bracketLeft, bracketRight, backslash, semicolon, quote, comma, period, slash
    /// "123": on the compact board (no number row), switches the top letter row to digits.
    case num

    /// Modifier keys are held, not typed; they never auto-repeat.
    var isModifier: Bool { [.shift, .ctrl, .cmd, .alt, .altRight].contains(self) }

    /// The modifier this key holds down, if it is one.
    var modifier: Modifiers? {
        switch self {
        case .shift: .shift
        case .ctrl: .control
        case .cmd: .command
        case .alt, .altRight: .option
        default: nil
        }
    }

    /// The USB HID usage code (page 0x07); nil for Sym, which only switches the layer.
    var hidUsage: UInt16? {
        switch self {
        case .a: 0x04; case .b: 0x05; case .c: 0x06; case .d: 0x07; case .e: 0x08; case .f: 0x09
        case .g: 0x0A; case .h: 0x0B; case .i: 0x0C; case .j: 0x0D; case .k: 0x0E; case .l: 0x0F
        case .m: 0x10; case .n: 0x11; case .o: 0x12; case .p: 0x13; case .q: 0x14; case .r: 0x15
        case .s: 0x16; case .t: 0x17; case .u: 0x18; case .v: 0x19; case .w: 0x1A; case .x: 0x1B
        case .y: 0x1C; case .z: 0x1D
        case .n1: 0x1E; case .n2: 0x1F; case .n3: 0x20; case .n4: 0x21; case .n5: 0x22
        case .n6: 0x23; case .n7: 0x24; case .n8: 0x25; case .n9: 0x26; case .n0: 0x27
        case .enter: 0x28; case .esc: 0x29; case .backspace: 0x2A; case .tab: 0x2B; case .space: 0x2C
        case .minus: 0x2D; case .equal: 0x2E; case .bracketLeft: 0x2F; case .bracketRight: 0x30
        case .backslash: 0x31; case .semicolon: 0x33; case .quote: 0x34; case .grave: 0x35
        case .comma: 0x36; case .period: 0x37; case .slash: 0x38
        case .right: 0x4F; case .left: 0x50; case .down: 0x51; case .up: 0x52
        case .ctrl: 0xE0; case .shift: 0xE1; case .alt: 0xE2; case .cmd: 0xE3; case .altRight: 0xE6
        case .sym, .num: nil
        }
    }

    /// The text printed on the key cap.
    var legend: String {
        switch self {
        case .esc: "esc"
        case .n1: "1"; case .n2: "2"; case .n3: "3"; case .n4: "4"; case .n5: "5"
        case .n6: "6"; case .n7: "7"; case .n8: "8"; case .n9: "9"; case .n0: "0"
        case .backspace: "⌫"
        case .tab: "tab"; case .sym: "sym"; case .num: "123"; case .shift: "⇧"; case .enter: "return"
        case .ctrl: "control"; case .cmd: "⌘"; case .alt, .altRight: "⌥"; case .space: ""
        case .left: "◀"; case .down: "▼"; case .right: "▶"; case .up: "▲"
        case .grave: "`"; case .minus: "-"; case .equal: "="; case .bracketLeft: "["; case .bracketRight: "]"
        case .backslash: "\\"; case .semicolon: ";"; case .quote: "'"; case .comma: ","; case .period: "."; case .slash: "/"
        default: rawValue.uppercased()
        }
    }

    /// What a letter key types while the Sym layer is on (punctuation the board has no room for).
    /// Every ASCII symbol is on it: top row ! @ # $ % ^ & * ( ), home row - = [ ] \\ ; ' / ?,
    /// bottom row _ + { } | : ", tab is ` (with Shift, ~), comma and period give < >.
    var symbol: KeyID? {
        switch self {
        case .q: .n1; case .w: .n2; case .e: .n3; case .r: .n4; case .t: .n5
        case .y: .n6; case .u: .n7; case .i: .n8; case .o: .n9; case .p: .n0
        case .a, .z: .minus; case .s, .x: .equal; case .d, .c: .bracketLeft; case .f, .v: .bracketRight
        case .g, .b: .backslash; case .h, .n: .semicolon; case .j, .m: .quote; case .k, .l: .slash
        case .comma: .comma; case .period: .period; case .tab: .grave
        default: nil
        }
    }

    /// Whether the Sym layer adds Shift to this key (so `l` gives ?, `q` gives !).
    var symbolShift: Bool {
        switch self {
        case .q, .w, .e, .r, .t, .y, .u, .i, .o, .p, .l, .z, .x, .c, .v, .b, .n, .m, .comma, .period: true
        default: false
        }
    }

    /// What this key types with Shift on a US Mac keyboard (for the legends while Shift is held).
    var shiftedLegend: String? {
        switch self {
        case .n1: "!"; case .n2: "@"; case .n3: "#"; case .n4: "$"; case .n5: "%"
        case .n6: "^"; case .n7: "&"; case .n8: "*"; case .n9: "("; case .n0: ")"
        case .minus: "_"; case .equal: "+"; case .bracketLeft: "{"; case .bracketRight: "}"; case .backslash: "|"
        case .semicolon: ":"; case .quote: "\""; case .comma: "<"; case .period: ">"; case .slash: "?"; case .grave: "~"
        default: nil
        }
    }

    /// The legend for this key on the Sym layer.
    var symbolLegend: String? {
        guard let s = symbol else { return nil }
        return symbolShift ? (s.shiftedLegend ?? s.legend) : s.legend
    }

    /// What a key types while the 123 layer is on (compact board): the top letter row becomes
    /// the digits, Tab becomes Esc.
    var number: KeyID? {
        switch self {
        case .q: .n1; case .w: .n2; case .e: .n3; case .r: .n4; case .t: .n5
        case .y: .n6; case .u: .n7; case .i: .n8; case .o: .n9; case .p: .n0
        case .tab: .esc
        default: nil
        }
    }

    /// Every key a HID code can come from (for the Mac's reverse lookup and the tests).
    static let byUsage: [UInt16: KeyID] = Dictionary(uniqueKeysWithValues: allCases.compactMap { k in k.hidUsage.map { ($0, k) } })
}

/// Held modifiers, as one byte on the wire.
struct Modifiers: OptionSet, Hashable, Codable {
    let rawValue: UInt8
    static let control = Modifiers(rawValue: 1)
    static let shift = Modifiers(rawValue: 2)
    static let option = Modifiers(rawValue: 4)
    static let command = Modifiers(rawValue: 8)
}

/// The Mac's virtual key codes (Carbon `kVK_…` numbers) by HID usage. The Mac app posts these.
enum MacKeyCodes {
    static func code(forUsage u: UInt16) -> UInt16? { table[u] }

    static let table: [UInt16: UInt16] = [
        0x04: 0, 0x16: 1, 0x07: 2, 0x09: 3, 0x0B: 4, 0x0A: 5, 0x1D: 6, 0x1B: 7, 0x06: 8, 0x19: 9,
        0x05: 11, 0x14: 12, 0x1A: 13, 0x08: 14, 0x15: 15, 0x1C: 16, 0x17: 17,
        0x1E: 18, 0x1F: 19, 0x20: 20, 0x21: 21, 0x23: 22, 0x22: 23, 0x2E: 24, 0x26: 25, 0x24: 26,
        0x2D: 27, 0x25: 28, 0x27: 29, 0x30: 30, 0x12: 31, 0x18: 32, 0x2F: 33, 0x0C: 34, 0x13: 35,
        0x28: 36, 0x0F: 37, 0x0D: 38, 0x34: 39, 0x0E: 40, 0x33: 41, 0x31: 42, 0x36: 43, 0x38: 44,
        0x11: 45, 0x10: 46, 0x37: 47, 0x2B: 48, 0x2C: 49, 0x35: 50, 0x2A: 51, 0x29: 53,
        0xE3: 55, 0xE1: 56, 0xE2: 58, 0xE0: 59, 0xE6: 61,
        0x50: 123, 0x4F: 124, 0x51: 125, 0x52: 126,
    ]
}
