# myBoard: privacy guarantees, and where the code enforces each one

> **Updated for the new apps.** Rows point at the Rust core (`core/`), the iOS app
> (`shells/ios/`) and the Mac host (`hosts/macos/`). Where a row still names the Swift prototype
> (`prototype/swift/`), that piece hasn't been ported yet. As each piece moves, update its row in
> the same commit.

What you type stays between you, your phone and your computer. This page lists each promise
and the code that keeps it, so you can check. If the code changes, update this page in the
same commit. The core's tests (`cargo test`) check the parts that can be tested; the
prototype's `Tests/DuoKeysTests.swift` › `DuoKeysPrivacyTests` still covers the app-side rows.

The prototype also showed these promises in plain words inside both apps
(`PrivacyText.points` in `prototype/swift/Shared/DuoKeys/Privacy.swift`); the new apps will
gain that screen when settings are ported.

| # | Guarantee | Where it is enforced | Tested by |
| --- | --- | --- | --- |
| 1 | **Local network only.** No relay, cloud or internet server. The phone finds the computer with Bonjour in the `local.` domain and connects straight to it. | Phone: `Connection.start()` (`shells/ios/App/Connection.swift`) browses only `_myboard._tcp` in `local.`, and its connections rule out cellular. Mac: `mac::advertise` (`hosts/macos/src/mac.rs`) announces only in `local.`. There is no other networking code in `shells/ios`, `hosts/macos`, `ffi` or `core`. | Code review: grep those folders for `URLSession`, `NWConnection`, `TcpStream`. |
| 2 | **Non-local peers are refused.** A connection from an address outside your network is dropped as soon as it connects. | `privacy::is_local` (`core/src/privacy.rs`): private IPv4, link-local, loopback, IPv6 ULA and link-local, IPv4-mapped by the IPv4 rules, and a public IPv6 address only if it is on the same /64 as this device (the apps pass their own addresses in). Called on both ends when a connection opens: `Connection.isLocalPeer` (phone, through `isLocalAddress` in `ffi/src/lib.rs`, also before dialling a typed address) and `serve` in `hosts/macos/src/main.rs`. | `privacy::tests::only_local_addresses_are_accepted`, `public_ipv6_on_our_own_subnet_counts_as_local`, `ffi` `address_and_code_checks` |
| 3 | **Only the paired phone is obeyed.** Pairing proves both sides know the 6-digit code without sending it, and recording the exchange doesn't allow offline guessing. A wrong code is rejected, and five wrong tries replace the code. Later connections need the kept paired key. | Pairing: SPAKE2 plus confirmations, `pairing::start` / `finish` / `confirmation` / `check`, and `pairing::after_wrong_code` (`core/src/pairing.rs`). The order of it all, on each side: `session` (`core/src/session.rs`); the Mac counts wrong codes in `wrong_code` (`hosts/macos/src/main.rs`). Connecting: `channel::host_accept` only completes the Noise `NNpsk0` handshake with a paired key (`core/src/channel.rs`). | `session.rs` › `a_wrong_code_ends_both_sides_and_the_phone_can_say_why`, `pairing_needs_a_code_on_screen_and_uses_it_once`, `an_unpaired_phone_is_turned_away`, `pairing::tests::a_wrong_code_is_caught_by_the_host_first`, `the_host_replaces_the_code_after_five_wrong_tries`, `channel::tests::an_unpaired_phone_can_not_connect`, `core/tests/link.rs` |
| 4 | **Encrypted end to end.** Every key and pointer event (and the phone's name) is sealed with ChaCha20-Poly1305 under per-connection session keys from a Noise handshake on the paired key, with a counter, so it can't be read, changed, replayed or reordered on the network. Old sessions stay unreadable even if the paired key leaks later (forward secrecy). Events that arrive unsealed are dropped. The key never leaves the two devices. | `channel::seal` / `channel::open` (`core/src/channel.rs`); `Message::travels_sealed` (`core/src/protocol.rs`); `privacy::accept_in_the_clear` (`core/src/privacy.rs`). | `channel::tests` (changed, replayed, reordered, other-session frames), `privacy::tests::events_in_the_clear_are_dropped`, `session.rs` › `the_host_never_acts_on_an_event_in_the_clear`, `nothing_typed_leaves_the_phone_before_the_channel_opens`, `a_tampered_frame_ends_the_session`, `link.rs` › `an_unpaired_peer_can_not_connect_read_or_forge` |
| 5 | **Nothing you type is logged.** Logs never contain key codes, characters or pointer positions, on either side. | `privacy::redact` (`core/src/privacy.rs`) is the only way an event may be described. `PairedKey`, `Channel` and the handshake states print no key bytes in `Debug`. The iOS app logs nothing. The Mac host prints only connection news (paired, connected to *phone name*, disconnected and why), never an event. | `privacy::tests::logs_never_name_a_key_or_a_position`, `pairing::tests::keys_hide_their_bytes_in_debug_output`, `channel::tests::debug_output_shows_no_keys`; code review of `println!` in `hosts/macos/src/main.rs` |
| 6 | **Nothing you type is stored.** Events live only in memory, for the moment it takes to send or post them. On disk there are only the paired keys. | Phone: `Keychain.swift` keeps one key per computer, `ThisDeviceOnly` (never synced or restored elsewhere); nothing else is written. Mac: `store.rs` writes only the paired keys, to one file readable only by you (0600). | `store::tests`; code review: no other file or defaults writes in `shells/ios` or `hosts/macos`. |
| 7 | **No analytics or tracking.** No code that phones home. | The core's only dependencies are open-source parsing and cryptography crates, listed with a reason each in `core/Cargo.toml` (`cargo tree` shows the rest); none does networking. The bridge adds UniFFI (code generation) and the OS random source; the Mac host adds the OS random source, a list of its own network addresses and CoreGraphics bindings, each with a reason in its `Cargo.toml`. The iOS app has no package dependencies (`shells/ios/project.yml`). | Code review: `core/`, `ffi/`, `hosts/macos/` `Cargo.toml`, `cargo tree`. |
| 8 | **The Mac app only posts.** It never reads your keyboard, clipboard, screen or other apps. | `hosts/macos/src/mac.rs` only posts events (`CGEvent::post`) and checks the right to (`CGPreflightPostEventAccess` / `CGRequestPostEventAccess`). It has no event taps, no Input Monitoring, no pasteboard and no screen capture. | Code review: `hosts/macos/src/mac.rs`. |
| 9 | **You can see and stop it.** Each side shows who it is connected to and can stop. | Phone: the top bar's dot (green connected, orange not, yellow paused) and text show the computer's name; **Pause** sends nothing (`Connection.paused`); the pairing sheet has **Disconnect**. Mac: Terminal shows "Connected to …" and Ctrl-C stops it (a menu with Pause comes with the menu-bar version). | — |

## What these guarantees don't cover

- **Crash reports.** If an app crashes, macOS or iOS may save a crash log (and share it with
  Apple only if you allowed that). myBoard keeps no history of events, but a crash log can
  include part of the memory in use at that moment.
- **Your network.** Anyone on the same Wi-Fi can see that the two devices are talking, and
  roughly how much, but not what is typed (guarantee 4). The `Hello` frame, sent in the
  clear, says only that this is myBoard and which protocol version.
- **Where keystrokes end up.** Once the Mac types for you, the keys go to whatever app is in
  front, as they would from any keyboard.
