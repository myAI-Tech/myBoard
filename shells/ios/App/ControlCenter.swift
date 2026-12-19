// ControlCenter.swift: the panel behind the "…" button, the camera ring and a held island.
//
// Laid out like the Mac's own Control Center rather than a list: the switches used most are
// round toggles along the top (lit when on), the extra rows of buttons are round toggles
// under them, and the few choices with more than two answers (which thumb, which computer,
// which icon) are pills that open a short list. Tap outside the panel to close it.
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

    var body: some View {
        let area = model.picture.area.rect
        ZStack(alignment: .top) {
            // The glass behind dims; a tap there closes the panel.
            Color.black.opacity(0.35)
                .contentShape(Rectangle())
                .onTapGesture(perform: close)
            // Its own height where that fits; on a short screen it scrolls.
            ViewThatFits(in: .vertical) {
                content
                ScrollView { content }
            }
            .frame(width: max(0, min(area.width - 24, 400)))
            .frame(maxHeight: max(0, area.height - 24))
            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 28))
            .overlay(RoundedRectangle(cornerRadius: 28).strokeBorder(.white.opacity(0.12), lineWidth: 1))
            .padding(.top, max(area.minY + 12, 12))
            .transition(.scale(scale: 0.92, anchor: .top).combined(with: .opacity))
        }
        .foregroundStyle(Color(model.look.legend))
        .environment(\.colorScheme, .dark)
    }

    private var content: some View {
        VStack(alignment: .leading, spacing: 16) {
            toggles
            rows
            pills
        }
        .padding(16)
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
            // Turn the device into this position and it switches to the computer chosen here.
            Menu {
                Picker("Computer", selection: Binding(
                    get: { Positions.computer(for: model.position) },
                    set: { Positions.set($0, for: model.position); model.connection.useDefault($0) })) {
                    Text("Don't switch").tag(String?.none)
                    ForEach(Keychain.computers(), id: \.self) { Text($0).tag(Optional($0)) }
                }
            } label: {
                Pill(symbol: "rectangle.2.swap", title: "When \(Positions.title(model.position))",
                     detail: Positions.computer(for: model.position) ?? "Don't switch")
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
            if model.picture.island != nil, !model.picture.islandDocked {
                Button { model.arrange(with: { $0.islandX = nil; $0.islandY = nil }); close() } label: {
                    Pill(symbol: "arrow.uturn.backward", title: "Put the island back", detail: "By the camera")
                }
            }
        }
        .buttonStyle(.plain)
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
