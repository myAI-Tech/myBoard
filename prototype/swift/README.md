# The Duo Keys prototype (Swift)

The working Swift prototype myBoard grew from, kept here as reference until the Rust core and
the new shells replace every part of it. It works end to end on a Surface Duo and a Mac.

**Source:** Unfold Adventures, commit `8cd1ab2` ("Duo Keys: fix the shifted board and glass
top-bar buttons", 2026-12-12). These files are byte-for-byte copies of that commit, in the same
folders, so paths in old notes still match. Nothing here has been changed.

| folder | what it is | replaced in myBoard by |
|---|---|---|
| `Shared/DuoKeys/` | keys, wire format, pairing, `SecureChannel`, privacy rules, TCP framing (both apps) | `core/` keys, protocol, pairing. Still to port: `SecureChannel` (ChaChaPoly), `Privacy.swift` (local-network check, redacted logs, storage allow-list), `FramedConnection` |
| `Sources/DuoKeys/` | the iOS shell: layout, input reducer, the keyboard screen, Bonjour transport, hinge reader, orientation lock | `core/` layout and input. Still to port: the screen, top bar (`TopBar`), per-posture sizes and grabber, one-handed dock, transports |
| `DuoKeysApp/` | the standalone iOS app's entry point and icon | `shells/ios/` (to come) |
| `Mac/DuoKeysMac/` | the Mac menu-bar helper: Bonjour server, pairing, `MacInput.plan`, CGEvent posting, two entitlement channels | `hosts/macos/` (to come) |
| `Tests/DuoKeysTests.swift` | the prototype's tests | ported into `core/` tests where the code was ported |

## Building it

`project.yml` holds the two app targets from Unfold Adventures with their Info.plist keys and
settings, unchanged apart from paths:

```bash
cd prototype/swift && xcodegen generate && open DuoKeysPrototype.xcodeproj
```

The tests still say `@testable import UnfoldPlayground`, since they were written against the
playground app, so they aren't part of this project. Read them as a spec, or point the
import at `DuoKeys` and add a test target if you need to run them.

Inside the playground app, Duo Keys also needed two hooks: an app delegate answering
orientations from `OrientationLock.mask`, and a Tools row opening `DuoKeysView(host:)`. The
standalone `DuoKeysApp.swift` already has both.

## Screenshots

`prototype/screens/DuoKeys*.png` are the prototype's screenshots (phone sideways, one-handed,
iPad, closed Duo, local network off, standalone app, rows, resizing), copied from the
Unfold Adventures repo root, where they were never committed.
