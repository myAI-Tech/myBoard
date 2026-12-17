// Widgets.swift: myBoard's Home Screen widgets (their own target, MyBoardWidgets).
//
//   Switcher  your paired computers; tap one to make it the one myBoard connects to
//   Trackpad  one tap opens myBoard connected to your default computer, as a trackpad
//
// A widget can't hold a connection or follow a finger, so both work through the app: the
// switcher changes the default (the app switches when it next comes to the front), and the
// trackpad widget opens the app with a myboard://connect link. They only see computer names
// (Shared.swift); the keys stay in the app's Keychain.

import AppIntents
import SwiftUI
import WidgetKit

@main
struct MyBoardWidgets: WidgetBundle {
    var body: some Widget {
        SwitcherWidget()
        TrackpadWidget()
    }
}

// MARK: What both widgets show

/// The paired computers and the default, as the app last shared them.
struct Computers: TimelineEntry {
    let date = Date()
    let names: [String]
    let chosen: String?

    static var now: Computers { Computers(names: Shared.computers, chosen: Shared.defaultComputer ?? Shared.computers.first) }
}

/// Redrawn whenever the app or the switcher asks (WidgetReload), not on a clock.
struct ComputersProvider: TimelineProvider {
    func placeholder(in context: Context) -> Computers { Computers(names: ["My Mac"], chosen: "My Mac") }
    func getSnapshot(in context: Context, completion: @escaping (Computers) -> Void) { completion(.now) }
    func getTimeline(in context: Context, completion: @escaping (Timeline<Computers>) -> Void) {
        completion(Timeline(entries: [.now], policy: .never))
    }
}

// MARK: Switcher

/// Makes a paired computer the default. Runs in the widget, without opening the app.
struct ChooseComputer: AppIntent {
    static let title: LocalizedStringResource = "Choose computer"
    @Parameter(title: "Computer") var name: String

    init() {}
    init(name: String) { self.name = name }

    func perform() async throws -> some IntentResult {
        if Shared.computers.contains(name) { Shared.defaultComputer = name }
        return .result()
    }
}

struct SwitcherWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "switcher", provider: ComputersProvider()) { entry in
            SwitcherView(entry: entry).containerBackground(.fill.tertiary, for: .widget)
        }
        .configurationDisplayName("Computers")
        .description("Pick the computer myBoard connects to.")
        .supportedFamilies([.systemSmall, .systemMedium])
    }
}

struct SwitcherView: View {
    let entry: Computers

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label("myBoard", systemImage: "keyboard").font(.caption.bold()).foregroundStyle(.secondary)
            if entry.names.isEmpty {
                Text("Pair a computer in myBoard first.").font(.caption)
            }
            ForEach(entry.names.prefix(4), id: \.self) { name in
                Button(intent: ChooseComputer(name: name)) {
                    HStack {
                        Image(systemName: name == entry.chosen ? "checkmark.circle.fill" : "circle")
                        Text(name).lineLimit(1)
                        Spacer(minLength: 0)
                    }
                    .font(.callout)
                }
                .buttonStyle(.plain)
            }
            Spacer(minLength: 0)
        }
    }
}

// MARK: Trackpad

struct TrackpadWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "trackpad", provider: ComputersProvider()) { entry in
            TrackpadView(entry: entry)
                .containerBackground(.fill.tertiary, for: .widget)
                .widgetURL(Shared.connectLink(trackpad: true))
        }
        .configurationDisplayName("Trackpad")
        .description("Open myBoard as a trackpad for your computer.")
        .supportedFamilies([.systemSmall, .accessoryCircular])
    }
}

struct TrackpadView: View {
    let entry: Computers
    @Environment(\.widgetFamily) private var family

    var body: some View {
        if family == .accessoryCircular {
            Image(systemName: "rectangle.and.hand.point.up.left").font(.title2)
        } else {
            VStack(spacing: 8) {
                Image(systemName: "rectangle.and.hand.point.up.left").font(.largeTitle)
                Text(entry.chosen ?? "Trackpad").font(.caption).lineLimit(1)
            }
        }
    }
}
