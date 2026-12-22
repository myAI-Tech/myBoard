// ControlCenter.swift: the panel behind the "…" button, the camera ring and a held island.
//
// Laid out like the Mac's own Control Center rather than a list: the switches used most are
// round toggles along the top (lit when on), the extra rows of buttons are round toggles
// under them, and the few choices with more than two answers (which thumb, which computer,
// which icon) are pills that open a short list. Tap outside the panel to close it.
//
// Tabs pick what the panel shows: Controls, Arrange, Screens (which computer each way the
// device is held) and Pro. On the closed Duo the tabs stand in the camera's column, past its
// status: sideways all along it (where the trackpad runs while the panel is shut), upright as
// a short stack under the clock and battery, like Mail's controls. Elsewhere they're a row
// across the panel's top. Sideways the panel itself is a narrow column beside that dock,
// rising from it towards the trackpad's end; the open tab tapped again folds it back down.
//
// Nothing here decides anything: every switch reads and writes the same model and
// arrangement the old menu did (core/src/tiles.rs `with_row`, core/src/arrange.rs for the
// thumb), so the panel is only a different face on the same settings.

import SwiftUI

struct ControlCenter: View {
    let model: KeyboardModel
    @Binding var showPairing: Bool
    @Binding var showBackPad: Bool
    @Binding var showIsland: Bool
    let close: () -> Void
    @State private var tab = Tab.controls
    /// The hold keys' legend is showing in place of the tab's contents.
    @State private var showLegend = false

    /// What the panel shows.
    enum Tab: CaseIterable {
        case controls, arrange, screens, pro
        var title: String {
            switch self {
            case .controls: "Controls"
            case .arrange: "Arrange"
            case .screens: "Screens"
            case .pro: "Pro"
            }
        }
        var symbol: String {
            switch self {
            case .controls: "switch.2"
            case .arrange: "slider.horizontal.3"
            case .screens: "rectangle.2.swap"
            case .pro: "star"
            }
        }
    }

    var body: some View {
        let area = model.picture.area.rect
        let rail = railFrame
        // Beside the rail (on the side away from the camera), else at the top, beside the
        // camera's column (the clock and battery iOS draws there).
        let top = model.picture.besideCamera(CGRect(x: area.minX + 12, y: area.minY + 12, width: area.width - 24, height: 100))
        // Sideways on the closed Duo the panel is a tall, narrow column right beside the tabs'
        // dock, two toggles across, rising from the dock towards the trackpad end: it keeps to
        // the camera's side of the glass instead of covering the keys.
        let sideways = rail != nil && area.width > area.height
        let low = (model.picture.menuButton?.rect.midY ?? 0) > area.midY
        let widest = sideways ? 232 : 420
        let width = max(0, min(rail == nil ? top.width : area.width - 24 - (rail?.width ?? 0) - 12, CGFloat(widest)))
        let x = rail.map { r in r.midX > area.midX ? r.minX - 12 - width / 2 : r.maxX + 12 + width / 2 } ?? top.midX
        ZStack(alignment: .topLeading) {
            // The glass behind dims; a tap there closes the panel.
            Color.black.opacity(0.35)
                .contentShape(Rectangle())
                .onTapGesture(perform: close)
            if let rail { tabRail.frame(width: rail.width, height: rail.height).position(x: rail.midX, y: rail.midY) }
            // Its own height where that fits; on a short screen it scrolls.
            VStack(spacing: 0) {
                if rail == nil { tabRow.padding([.horizontal, .top], 16) }
                ViewThatFits(in: .vertical) {
                    content
                    ScrollView { content }
                }
            }
            .frame(width: width)
            // Sideways it runs the glass's height, like the dock beside it.
            .frame(minHeight: sideways ? max(0, area.height - 24) : nil, maxHeight: max(0, area.height - 24),
                   alignment: .top)
            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 28))
            .overlay(RoundedRectangle(cornerRadius: 28).strokeBorder(.white.opacity(0.12), lineWidth: 1))
            .offset(x: x - width / 2, y: area.minY + 12)
            .transition(sideways
                ? .move(edge: low ? .bottom : .top).combined(with: .opacity)
                : .scale(scale: 0.92, anchor: .top).combined(with: .opacity))
        }
        .foregroundStyle(Color(model.look.legend))
        .environment(\.colorScheme, .dark)
    }

    @ViewBuilder private var content: some View {
        VStack(alignment: .leading, spacing: 16) {
            if showLegend {
                legend
            } else {
                tabContents
            }
        }
        .padding(16)
    }

    @ViewBuilder private var tabContents: some View {
        VStack(alignment: .leading, spacing: 16) {
            switch tab {
            case .controls:
                toggles
                rows
                pills
                Button { showLegend = true } label: {
                    Pill(symbol: "info.circle", title: "Hold keys", detail: "What the coloured corners do")
                }
                .buttonStyle(.plain)
            case .arrange:
                ArrangeTab(model: model, close: close)
            case .screens:
                screens
            case .pro:
                pro
            }
        }
    }

    /// The hold keys, like a glossary (core/src/holds.rs): each key's cap with its coloured
    /// corner, and what holding it does.
    private var legend: some View {
        VStack(alignment: .leading, spacing: 10) {
            HStack {
                Button { showLegend = false } label: { Label("Back", systemImage: "chevron.left") }
                    .buttonStyle(.plain)
                Spacer()
                Text("Hold keys").font(.headline)
                Spacer()
            }
            Text("Hold one of these a moment, alone, and it does this instead of typing.")
                .font(.caption).foregroundStyle(.secondary)
            ForEach(Array(holdLegend().enumerated()), id: \.offset) { _, line in
                HStack(spacing: 12) {
                    Text(line.key)
                        .font(.callout.monospaced())
                        .frame(width: 48, height: 36)
                        .background(RoundedRectangle(cornerRadius: 7).fill(.white.opacity(0.1)))
                        .overlay {
                            HoldCorner(radius: 7, arm: 7)
                                .stroke(line.colour.color, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                                .padding(1.5)
                        }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(line.does).font(.callout)
                        Text(line.colour.meaning).font(.caption2).foregroundStyle(.secondary)
                    }
                }
            }
        }
    }

    // MARK: The tabs

    /// On the closed Duo: the tabs stand in the camera's column, past the status iOS draws by
    /// it (core/src/arrange.rs `camera_column`, `status_by`), and the panel sits beside them.
    /// Sideways the rail runs the column's length; upright it's a short stack of pills just
    /// under the clock and battery (above them, held upside down), as Mail's controls sit
    /// there. `nil` on screens with no camera ring.
    private var railFrame: CGRect? {
        let area = model.picture.area.rect
        guard let ring = model.picture.menuButton?.rect else { return nil }
        let status = ring.height * 3 + 12 // the ring and the status beside it, and a gap
        let low = ring.midY > area.midY
        var (top, bottom) = low ? (area.minY + 12, ring.maxY - status) : (ring.minY + status, area.maxY - 12)
        if area.height > area.width {
            // Upright: as tall as the tabs need, by the status.
            let stack = CGFloat(Tab.allCases.count) * 72 + 12
            if low { top = max(top, bottom - stack) } else { bottom = min(bottom, top + stack) }
        }
        guard bottom - top > 120 else { return nil }
        return CGRect(x: ring.midX - 32, y: top, width: 64, height: bottom - top)
    }

    /// The tabs standing in the camera's column.
    private var tabRail: some View {
        VStack(spacing: 8) {
            ForEach(Tab.allCases, id: \.self) { t in
                // The tab that's open, tapped again, folds the panel back into the dock.
                Button { if tab == t { close() } else { tab = t; showLegend = false } } label: {
                    VStack(spacing: 3) {
                        Image(systemName: t.symbol).font(.system(size: 18, weight: .medium))
                        Text(t.title).font(.system(size: 9)).lineLimit(1).minimumScaleFactor(0.7)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(RoundedRectangle(cornerRadius: 14).fill(tab == t ? accent : .white.opacity(0.1)))
                    .foregroundStyle(tab == t ? .black : .white)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(tab == t ? .isSelected : [])
            }
        }
        .padding(6)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 20))
    }

    /// The tabs as a row across the panel's top.
    private var tabRow: some View {
        HStack(spacing: 6) {
            ForEach(Tab.allCases, id: \.self) { t in
                Button { tab = t; showLegend = false } label: {
                    Label(t.title, systemImage: t.symbol)
                        .labelStyle(.titleAndIcon)
                        .font(.caption.bold())
                        .lineLimit(1).minimumScaleFactor(0.7)
                        .padding(.vertical, 8)
                        .frame(maxWidth: .infinity)
                        .background(Capsule().fill(tab == t ? accent : .white.opacity(0.1)))
                        .foregroundStyle(tab == t ? .black : .white)
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(tab == t ? .isSelected : [])
            }
        }
    }

    // MARK: The round toggles

    /// The switches used most, one tap each.
    private var toggles: some View {
        let paused = model.connection.paused
        let trackpad = model.picture.trackpadMode
        return LazyVGrid(columns: grid, alignment: .center, spacing: 14) {
            RoundToggle(title: paused ? "Paused" : "Typing", symbol: paused ? "pause.fill" : "keyboard",
                        on: !paused, accent: accent) { model.connection.paused.toggle() }
            RoundToggle(title: "Trackpad", symbol: "rectangle.and.hand.point.up.left",
                        on: trackpad, accent: accent) { model.chooseTrackpad(!trackpad); close() }
            RoundToggle(title: "Arrange", symbol: "slider.horizontal.3", on: false, accent: accent) {
                model.arranging = true; close()
            }
            RoundToggle(title: "One capital", symbol: "shift", on: model.shiftToggles, accent: accent) {
                model.shiftToggles.toggle()
            }
            RoundToggle(title: "Back pad", symbol: "hand.point.up.left", on: model.rearTrackpad, accent: accent) {
                showBackPad = true; close()
            }
            RoundToggle(title: "Status bar", symbol: "capsule.portrait", on: showIsland, accent: accent) {
                showIsland.toggle()
            }
        }
    }

    /// The extra rows of buttons, each on or off (on puts it just above the keys; Arrange
    /// moves it).
    private var rows: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Rows").font(.caption.bold()).foregroundStyle(.secondary)
            LazyVGrid(columns: grid, alignment: .center, spacing: 14) {
                ForEach(buttonRows(), id: \.self) { row in
                    let on = hasRow(arrangement: model.arrangement, row: row)
                    RoundToggle(title: row.title, symbol: row.symbol, on: on, accent: accent) {
                        model.arrange(withRow(arrangement: model.arrangement, row: row, on: !on))
                    }
                }
            }
        }
    }

    // MARK: The pills

    /// The choices with more than two answers.
    private var pills: some View {
        VStack(spacing: 8) {
            Button { showPairing = true; close() } label: {
                Pill(symbol: "desktopcomputer", title: model.connection.currentName ?? "Computers", detail: "Pair or switch")
            }
            // One hand, held upright: which thumb the arc fans round.
            Menu {
                Picker("One hand", selection: Binding(
                    get: { model.arrangement.leftHand },
                    set: { hand in model.arrange(with: { $0.leftHand = hand }) })) {
                    Text("Camera's side").tag(Bool?.none)
                    Text("Left thumb").tag(Optional(true))
                    Text("Right thumb").tag(Optional(false))
                }
            } label: {
                Pill(symbol: "hand.raised", title: "One hand", detail: thumb)
            }
            Menu {
                Picker("App icon", selection: Binding(get: { AppIcons.current }, set: { AppIcons.use($0) })) {
                    ForEach(AppIcons.all, id: \.name) { Text($0.title).tag($0.name) }
                }
            } label: {
                Pill(symbol: "app.badge", title: "App icon",
                     detail: AppIcons.all.first { $0.name == AppIcons.current }?.title ?? "")
            }
        }
        .buttonStyle(.plain)
    }

    /// Screens (Pro): which computer each way of holding the device switches to. Turn the
    /// device and it swaps computers (KeyboardModel.positionChanged). Every way of holding
    /// this posture is listed, the one now first, so they can all be set from here.
    private var screens: some View {
        let now = model.position
        let posture = now.split(separator: ".").first.map(String.init) ?? ""
        let ways = ["sideways", "sideways-flipped", "upright", "upside-down"].map { "\(posture).\($0)" }
        let positions = [now] + ways.filter { $0 != now }
        return VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("Turn to switch computers").font(.headline)
                Text("PRO").font(.caption2.bold()).padding(.horizontal, 6).padding(.vertical, 2)
                    .background(Capsule().fill(accent.opacity(0.3)))
            }
            Text("Hold the device each way and it switches to the computer chosen for it: sideways for the Mac, upright for the PC, say.")
                .font(.caption).foregroundStyle(.secondary)
            ForEach(positions, id: \.self) { position in
                Menu {
                    Picker("Computer", selection: Binding(
                        get: { Positions.computer(for: position) },
                        set: { name in
                            Positions.set(name, for: position)
                            if position == now { model.connection.useDefault(name) }
                        })) {
                        Text("Don't switch").tag(String?.none)
                        ForEach(Keychain.computers(), id: \.self) { Text($0).tag(Optional($0)) }
                    }
                } label: {
                    Pill(symbol: position == now ? "rectangle.2.swap" : "rotate.right",
                         title: position == now ? "Now: \(Positions.title(position))" : Positions.title(position),
                         detail: Positions.computer(for: position) ?? "Don't switch")
                }
            }
            Button { showPairing = true; close() } label: {
                Pill(symbol: "desktopcomputer", title: "Computers", detail: "\(Keychain.computers().count) paired")
            }
        }
        .buttonStyle(.plain)
    }

    /// The bubbles you can float over the glass (core/src/bubbles.rs): a finger count for
    /// swipes, and held modifiers. Up to three at once; drag them in Arrange.
    private static let bubbleChoices: [(title: String, symbol: String, fingers: Bool, mods: UInt8)] = [
        ("Fingers", "hand.raised.fingers.spread", true, 0),
        ("⇧ Shift", "shift", false, 2),
        ("⌃⌥ Ctrl Alt", "control", false, 1 | 4),
        ("⌘ Cmd", "command", false, 8),
    ]

    /// Pro: the bubbles (free while in testing), and what's coming in the one-time unlock.
    private var pro: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Bubbles").font(.headline)
            Text("Hold a bubble and tap a key, or tap it to lock its keys on. Hold Fingers and swipe with another finger to swipe with that many; slide on it to change the count. At 1 it drags: windows and selections move with your finger, like the Mac's three-finger drag. Drag them in Arrange.")
                .font(.caption).foregroundStyle(.secondary)
            LazyVGrid(columns: grid, alignment: .center, spacing: 14) {
                ForEach(Self.bubbleChoices.indices, id: \.self) { i in
                    let c = Self.bubbleChoices[i]
                    let bubbles = model.arrangement.bubbles
                    let at = bubbles.firstIndex { $0.fingers == c.fingers && $0.mods == c.mods }
                    RoundToggle(title: c.title, symbol: c.symbol, on: at != nil, accent: accent) {
                        model.arrange(with: { a in
                            if let at { a.bubbles.remove(at: at) } else if a.bubbles.count < 3 {
                                a.bubbles.append(newBubble(fingers: c.fingers, mods: c.mods, others: UInt32(a.bubbles.count)))
                            }
                        })
                    }
                }
            }
            Text("Swipe typing").font(.headline).padding(.top, 8)
            Text("Slide across the letters and lift to type a word; a tap still types one letter. Always on in Hex. Words are matched on this phone from a built-in list: nothing is sent or learned.")
                .font(.caption).foregroundStyle(.secondary)
            LazyVGrid(columns: grid, alignment: .center, spacing: 14) {
                RoundToggle(title: "Every style", symbol: "scribble", on: model.swipeTyping, accent: accent) {
                    model.swipeTyping.toggle()
                }
            }
            Text("Quick styles").font(.headline).padding(.top, 8)
            Text("Hold Q to switch to the next of these, in this order. Turn them all off to stop it.")
                .font(.caption).foregroundStyle(.secondary)
            LazyVGrid(columns: grid, alignment: .center, spacing: 14) {
                ForEach(BoardMode.all, id: \.self) { mode in
                    let on = model.quickStyles.contains(mode)
                    RoundToggle(title: mode.title, symbol: mode.symbol, on: on, accent: accent) {
                        if on { model.quickStyles.removeAll { $0 == mode } } else { model.quickStyles.append(mode) }
                    }
                }
            }
            Text("Coming with Pro").font(.headline).padding(.top, 8)
            let items = [("hand.tap", "Hold keys", "Your own command on a held key, colour-coded"),
                         ("square.grid.3x3.square", "Free-form pieces", "Put tiles anywhere on the glass"),
                         ("command", "Chords", "Your own combinations, one tap each")]
            ForEach(items.indices, id: \.self) { i in
                Pill(symbol: items[i].0, title: items[i].1, detail: items[i].2)
            }
        }
    }

    private var thumb: String {
        switch model.arrangement.leftHand {
        case .some(true): "Left thumb"
        case .some(false): "Right thumb"
        case .none: "Camera's side"
        }
    }

    /// Three a row in a narrow panel, as many as fit in a wide one.
    private var grid: [GridItem] { [GridItem(.adaptive(minimum: 76), spacing: 10)] }
    private var accent: Color { Color(model.look.accent) }
}

/// A round toggle with its name under it, lit with the accent when on (like Control Center's).
struct RoundToggle: View {
    let title: String
    let symbol: String
    let on: Bool
    let accent: Color
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 6) {
                Image(systemName: symbol)
                    .font(.system(size: 20, weight: .medium))
                    .frame(width: 54, height: 54)
                    .background(Circle().fill(on ? accent : .white.opacity(0.12)))
                    .foregroundStyle(on ? .black : .white)
                Text(title).font(.caption2).lineLimit(1).minimumScaleFactor(0.7)
            }
            .frame(maxWidth: .infinity)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityValue(on ? "On" : "Off")
        .sensoryFeedback(.selection, trigger: on)
        .animation(.easeOut(duration: 0.15), value: on)
    }
}

/// A wide pill: an icon, a name, and the current choice on the right.
struct Pill: View {
    let symbol: String
    let title: String
    let detail: String

    var body: some View {
        HStack(spacing: 10) {
            Image(systemName: symbol).frame(width: 22)
            Text(title).lineLimit(1)
            Spacer(minLength: 8)
            Text(detail).foregroundStyle(.secondary).lineLimit(1)
            Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
        }
        .font(.callout)
        .padding(.horizontal, 14).padding(.vertical, 11)
        .background(.white.opacity(0.08), in: Capsule())
        .contentShape(Capsule())
    }
}
