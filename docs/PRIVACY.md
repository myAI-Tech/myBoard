# myBoard: privacy guarantees, and where the code enforces each one

> **Carried over from the Duo Keys prototype** (Unfold Adventures `Docs/DUOKEYS_PRIVACY.md` at commit `8cd1ab2`),
> renamed for myBoard. Code paths and identifiers below (`Shared/DuoKeys/...`, `DuoKeysServer`,
> `_dukeys._tcp`) name the Swift prototype, now in `prototype/swift/`. As the Rust core and new apps
> take each piece over, update the row to point at the new code, in the same commit.

What you type stays between you, your phone and your computer. This page lists each promise
and the code that keeps it, so you can check. If the code changes, update this page in the
same commit. `Tests/DuoKeysTests.swift` › `DuoKeysPrivacyTests` checks the parts that can be
tested.

The same promises in plain words appear in the app: myBoard › gear › **Privacy** on the
phone, and **Privacy** in the Mac menu-bar app. Both read them from `PrivacyText.points`
(`Shared/DuoKeys/Privacy.swift`).

| # | Guarantee | Where it is enforced | Tested by |
| --- | --- | --- | --- |
| 1 | **Local network only.** No relay, cloud or internet server. The phone finds the Mac with Bonjour in the `local.` domain and connects straight to it. | `NetworkTransport.start()` browses only `local.`. `DuoKeysServer.start()` advertises only in `local.`. `FramedConnection.parameters` rules out cellular. There is no other networking code in `Sources/DuoKeys`, `Shared/DuoKeys` or `Mac/DuoKeysMac`. | Code review: grep those folders for `URLSession` / `NWConnection`. |
| 2 | **Non-local peers are refused.** A connection from an address outside your network is dropped as soon as it connects. | `FramedConnection.isLocalPeer(_:)` uses `LocalNetwork.isLocal(_:onLinkPrefixes:)`: private IPv4, link-local, loopback, IPv6 ULA and link-local, and a public IPv6 address only if it is on the same /64 subnet as this device (`LocalNetwork.ownAddresses()`). The Connect by address fallback (`NetworkTransport.connect(address:code:)`) applies the same check before dialling. The Mac calls it in `DuoKeysServer.accept(_:)` (`onState`, at `.ready`). The phone calls it in `NetworkTransport.connect(_:code:)` (at `.ready`). | `onlyLocalAddressesAreAccepted` |
| 3 | **Only the paired phone is obeyed.** Pairing proves both sides know the 6-digit code without sending it. A wrong code is rejected, and five wrong tries replace the code. | `Pairing.key`, `Pairing.proof` and `Pairing.verify` (HKDF-SHA256 key from the code and two fresh nonces; HMAC proofs bound to a role). `DuoKeysServer.handle(_:)`: `.proof` refuses a bad proof; `.sealed` ignores anything until a channel exists. | `anUnpairedPeerCantReadOrForgeEvents`, `pairingAcceptsTheRightCodeAndRejectsAWrongOne` |
| 4 | **Encrypted end to end.** Every key and pointer event is sealed with ChaChaPoly under the pairing key, with a sequence number, so it can't be read, changed or replayed on the network. This is our own authenticated encryption, not TLS. The key never leaves the two devices. | `SecureChannel.seal` / `SecureChannel.open` (`Shared/DuoKeys/Pairing.swift`). `NetworkTransport.send(_:)` sends only sealed frames. | `anUnpairedPeerCantReadOrForgeEvents`, the seal and replay tests |
| 5 | **Nothing you type is logged.** Logs never contain key codes, characters or pointer positions, on either side. Debug builds keep only counts of events by kind; release builds keep nothing. | `Redact.kind(_:)` and `DuoKeysLog.note(_:side:)` (`Shared/DuoKeys/Privacy.swift`) are the only logging in myBoard. They are called from `NetworkTransport.send(_:)` and `DuoKeysServer.handle(_:)`. There is no other `print` / `NSLog` / `Logger` in the myBoard folders. The Mac menu's event counters (`DuoKeysServer.Counters`) are numbers only: received, typed, held back, and why the last one was held back. | `logsNeverNameAKeyOrAPosition` |
| 6 | **Nothing you type is stored.** Events live only in memory, for the moment it takes to send or post them. On disk there are only settings and the pairing code for each Mac. | `DuoKeysStore` lists every UserDefaults key myBoard may write. No file APIs are used in the myBoard folders. | `nothingStoredHoldsEventData` |
| 7 | **No analytics or third-party code.** | The project has no package dependencies (see `project.yml`). myBoard imports only Apple frameworks. | Code review: `project.yml` has no `packages:`. |
| 8 | **The Mac app only posts.** It never reads your keyboard, clipboard, screen or other apps. | `MacInjector` asks only for the right to post events (`CGPreflightPostEventAccess` / `CGRequestPostEventAccess`). It has no event taps, no Input Monitoring, no pasteboard and no screen capture. The App Store build is sandboxed (`DuoKeysMac-AppStore.entitlements`: network server and client only). | Code review: `Mac/DuoKeysMac`. |
| 9 | **You can see and stop it.** Each side shows who it is connected to and has one-tap pause and disconnect. | Phone: the top-bar dot (green connected, orange not, yellow paused) opens settings, which has **Pause (send nothing)** (`DuoKeysController.paused`) and **Disconnect**. Mac: the menu shows "Connected to …", with **Pause input** and **Disconnect**. | — |

## What these guarantees don't cover

- **Crash reports.** If an app crashes, macOS or iOS may save a crash log (and share it with
  Apple only if you allowed that). myBoard keeps no history of events, but a crash log can
  include part of the memory in use at that moment.
- **Your network.** Anyone on the same Wi-Fi can see that the two devices are talking, but
  not what is typed (guarantee 4).
- **Where keystrokes end up.** Once the Mac types for you, the keys go to whatever app is in
  front, as they would from any keyboard.
