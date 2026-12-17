// WidgetReload.swift: asks iOS to redraw the widgets after the paired list or the default
// computer changes. Used by both the app and the widgets.

import WidgetKit

enum WidgetReload {
    static func all() { WidgetCenter.shared.reloadAllTimelines() }
}
