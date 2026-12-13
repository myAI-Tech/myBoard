# myBoard: privacy guarantees, and where the code enforces each one

> **Partly carried over from the Duo Keys prototype.** Rows 2 to 5 now point at the Rust core
> (`core/`). The rest still name the Swift prototype in `prototype/swift/` (`Shared/DuoKeys/...`,
> `DuoKeysServer`, `_dukeys._tcp`) until the new apps replace it. As each piece moves, update its
> row in the same commit.
>
> For a plain-language walk-through of pairing, the encrypted channel and the wire format, see
> [HOW_IT_STAYS_PRIVATE.md](HOW_IT_STAYS_PRIVATE.md).

What you type stays between you, your phone and your computer. This page lists each promise
and the code that keeps it, so you can check. If the code changes, update this page in the
same commit. The core's tests (`cargo test`) check the parts that can be tested; the
prototype's `Tests/DuoKeysTests.swift` › `DuoKeysPrivacyTests` still covers the app-side rows.

The same promises in plain words appear in the app: myBoard › gear › **Privacy** on the
phone, and **Privacy** in the Mac menu-bar app. Both read them from `PrivacyText.points`
(`Shared/DuoKeys/Privacy.swift`).

| # | Guarantee | Where it is enforced | Tested by |
| --- | --- | --- | --- |
| 1 | **Local network only.** No relay, cloud or internet server. The phone finds the Mac with Bonjour in the `local.` domain and connects straight to it. | `NetworkTransport.start()` browses only `local.`. `DuoKeysServer.start()` advertises only in `local.`. `FramedConnection.parameters` rules out cellular. There is no other networking code in `Sources/DuoKeys`, `Shared/DuoKeys` or `Mac/DuoKeysMac`. | Code review: grep those folders for `URLSession` / `NWConnection`. |
| 2 | **Non-local peers are refused.** A connection from an address outside your network is dropped as soon as it connects. | `privacy::is_local` (`core/src/privacy.rs`): private IPv4, link-local, loopback, IPv6 ULA and link-local, IPv4-mapped by the IPv4 rules, and a public IPv6 address only if it is on the same /64 as this device (the apps pass their own prefixes in). Each app must call it when a connection is ready, on both ends (prototype: `FramedConnection.isLocalPeer(_:)`). | `privacy::tests::only_local_addresses_are_accepted`, `public_ipv6_on_our_own_subnet_counts_as_local` |
| 3 | **Only the paired phone is obeyed.** Pairing proves both sides know the 6-digit code without sending it, and recording the exchange doesn't allow offline guessing. A wrong code is rejected, and five wrong tries replace the code. Later connections need the kept paired key. | Pairing: SPAKE2 plus confirmations, `pairing::start` / `finish` / `confirmation` / `check`, and `pairing::after_wrong_code` (`core/src/pairing.rs`). Connecting: `channel::host_accept` only completes the Noise `NNpsk0` handshake with a paired key (`core/src/channel.rs`). | `pairing::tests::a_wrong_code_is_caught_by_the_host_first`, `the_host_replaces_the_code_after_five_wrong_tries`, `channel::tests::an_unpaired_phone_can_not_connect`, `core/tests/link.rs` |
| 4 | **Encrypted end to end.** Every key and pointer event (and the phone's name) is sealed with ChaCha20-Poly1305 under per-connection session keys from a Noise handshake on the paired key, with a counter, so it can't be read, changed, replayed or reordered on the network. Old sessions stay unreadable even if the paired key leaks later (forward secrecy). Events that arrive unsealed are dropped. The key never leaves the two devices. | `channel::seal` / `channel::open` (`core/src/channel.rs`); `Message::travels_sealed` (`core/src/protocol.rs`); `privacy::accept_in_the_clear` (`core/src/privacy.rs`). | `channel::tests` (changed, replayed, reordered, other-session frames), `privacy::tests::events_in_the_clear_are_dropped`, `link.rs` › `an_unpaired_peer_can_not_connect_read_or_forge` |
| 5 | **Nothing you type is logged.** Logs never contain key codes, characters or pointer positions, on either side. Debug builds keep only counts of events by kind; release builds keep nothing. | `privacy::redact` (`core/src/privacy.rs`) is the only way an event may be described. `PairedKey`, `Channel` and the handshake states print no key bytes in `Debug`. App side (prototype): `DuoKeysLog.note(_:side:)` is the only logging; the Mac menu's counters (`DuoKeysServer.Counters`) are numbers only. | `privacy::tests::logs_never_name_a_key_or_a_position`, `pairing::tests::keys_hide_their_bytes_in_debug_output`, `channel::tests::debug_output_shows_no_keys` |
| 6 | **Nothing you type is stored.** Events live only in memory, for the moment it takes to send or post them. On disk there are only settings and the pairing code for each Mac. | `DuoKeysStore` lists every UserDefaults key myBoard may write. No file APIs are used in the myBoard folders. | `nothingStoredHoldsEventData` |
| 7 | **No analytics or tracking.** No code that phones home. | The core's only dependencies are open-source parsing and cryptography crates, listed with a reason each in `core/Cargo.toml` (`cargo tree` shows the rest); none does networking. The prototype has no package dependencies (see `project.yml`). | Code review: `core/Cargo.toml`, `cargo tree`. |
| 8 | **The Mac app only posts.** It never reads your keyboard, clipboard, screen or other apps. | `MacInjector` asks only for the right to post events (`CGPreflightPostEventAccess` / `CGRequestPostEventAccess`). It has no event taps, no Input Monitoring, no pasteboard and no screen capture. The App Store build is sandboxed (`DuoKeysMac-AppStore.entitlements`: network server and client only). | Code review: `Mac/DuoKeysMac`. |
| 9 | **You can see and stop it.** Each side shows who it is connected to and has one-tap pause and disconnect. | Phone: the top-bar dot (green connected, orange not, yellow paused) opens settings, which has **Pause (send nothing)** (`DuoKeysController.paused`) and **Disconnect**. Mac: the menu shows "Connected to …", with **Pause input** and **Disconnect**. | — |

## What these guarantees don't cover

- **Crash reports.** If an app crashes, macOS or iOS may save a crash log (and share it with
  Apple only if you allowed that). myBoard keeps no history of events, but a crash log can
  include part of the memory in use at that moment.
- **Your network.** Anyone on the same Wi-Fi can see that the two devices are talking, and
  roughly how much, but not what is typed (guarantee 4). The `Hello` frame, sent in the
  clear, says only that this is myBoard and which protocol version.
- **Where keystrokes end up.** Once the Mac types for you, the keys go to whatever app is in
  front, as they would from any keyboard.
