# How myBoard keeps what you type private

This page explains, in plain words, how your phone and your computer find each other, prove
who they are, and lock everything you type so that nobody else on the network can read it or
fake it. You don't need to know any cryptography to follow it. Each section ends with where
the code lives, if you want to check.

For the list of promises and the test behind each one, see [PRIVACY.md](PRIVACY.md).

This page is about connecting over your network. **Bluetooth mode** is different: the phone is
an ordinary Bluetooth keyboard, protected by Bluetooth's own pairing and encryption rather than
the steps below ([PRIVACY.md](PRIVACY.md), row 14).

## The short version

1. **The first time**, your computer shows a 6-digit code and you type it on your phone. The
   two devices use it to agree on a long secret key, without ever sending the code.
2. **Both devices keep that key.** You won't need the code again for this pair.
3. **Every time they connect**, they use the key to set up a fresh lock for this connection
   only.
4. **Everything you type or point** travels inside that lock. Anything that has been changed,
   repeated or sent by someone else is thrown away, and the connection ends.
5. **It never leaves your own network.** No server, no account, no cloud, and nothing you type
   is ever written down.

## 1. Pairing: turning six digits into a strong key

A 6-digit code is easy to type, but it's weak: there are only a million of them, and a
computer can try a million guesses in under a second. So the code must never be something an
eavesdropper can test guesses against.

myBoard pairs with **SPAKE2**, a "password-authenticated key exchange". Think of it like
this: each device mixes the code with a random number that only it knows, and sends the
result. Each one then combines what it received with its own random number. If both used the
same code, they land on the same secret. If the codes differ, they land on unrelated secrets.

What makes it safe:

- **The code is never sent**, not even scrambled.
- **Recording the exchange doesn't help.** Someone on your Wi-Fi who saves every byte still
  can't try codes offline, because without either device's random number the messages say
  nothing about the code. Their only option is to guess live, one guess per attempt, against
  your computer.
- **Live guessing is cut short.** After 5 wrong tries, your computer throws the code away and
  shows a new one.

SPAKE2 itself doesn't tell either side whether the codes matched. So each device then sends a
short **confirmation**: a fingerprint of the secret, labelled "phone" or "host" so neither can
be passed off as the other. Your computer checks the phone's confirmation first, so a wrong
code is caught before it gives anything away.

When both confirmations check out, each device turns the secret into the **paired key** and
keeps it (the phone in its Keychain). The code has done its job and is forgotten.

*In the code:* [`core/src/pairing.rs`](../core/src/pairing.rs).

## 2. Connecting: a fresh lock every time

Each time the phone connects, the two devices run a short handshake from the
[Noise Protocol Framework](https://noiseprotocol.org/), a well-studied recipe used by
WireGuard and WhatsApp. myBoard uses the pattern called `NNpsk0`:

- Each device makes a **throwaway key pair** for this connection only.
- They combine those with the **paired key**. Only a device that holds the paired key can
  finish the handshake, so a stranger can't connect, and nobody can pretend to be your
  computer.
- The result is a pair of **session keys**, one for each direction, used only for this
  connection.

Because the throwaway keys are deleted when the connection ends, **old sessions stay
unreadable** even if the paired key leaks one day. This property is called forward secrecy.

Your computer may be paired with several phones. It simply tries each paired key until one
fits, so the phone never has to announce who it is.

*In the code:* [`core/src/channel.rs`](../core/src/channel.rs) (`phone_start`,
`host_accept`, `phone_finish`).

## 3. Typing: every event sealed

Every key press, pointer move, click and scroll, and even your phone's name, is **sealed**
before it's sent. Sealing uses ChaCha20-Poly1305, the same encryption that protects most
phone web traffic. It does two things at once:

- **It hides the contents.** On the network, a key press looks like random bytes. Even
  pressing the same key twice looks different each time.
- **It proves the contents.** Each sealed message carries a tag that only the session key can
  make. If even one bit is changed, the tag doesn't match and the message is refused.

Each direction also **counts** its messages, and the count is part of the seal. The receiver
expects exactly the next number, so a message that is **replayed, reordered or dropped**
doesn't open. Any message that fails to open **ends the connection**. There's no "try to
carry on" mode that an attacker could abuse.

Finally, a key press that arrives **unsealed** is never acted on, whoever sent it. Only the
handshake messages are allowed in the clear.

*In the code:* `seal` and `open` in [`core/src/channel.rs`](../core/src/channel.rs), and
`accept_in_the_clear` in [`core/src/privacy.rs`](../core/src/privacy.rs).

## 4. Staying on your network

- **Finding each other.** The phone looks for your computer with Bonjour, which only works on
  the local network. If that's blocked, you can type the computer's address instead.
- **Refusing outsiders.** Both sides check the other's address the moment a connection
  opens. Only home and office network addresses pass (`192.168.x.x`, `10.x.x.x`, the IPv6
  equivalents, and public IPv6 addresses on your own subnet). An address from the internet is
  dropped before anything else happens.
- **No servers.** myBoard has no server, relay, account, analytics or crash reporter of its
  own. There's nothing to send your typing to.

*In the code:* `is_local` in [`core/src/privacy.rs`](../core/src/privacy.rs).

## 5. Nothing kept

- **Nothing you type is stored.** Events exist in memory only for the moment it takes to send
  or post them.
- **Logs never name a key or a position.** The only way myBoard describes an event is by its
  kind, such as "key" or "pointer", never which key or where. Even the paired key prints as
  `PairedKey(..)` if it ends up in a log by mistake.

*In the code:* `redact` in [`core/src/privacy.rs`](../core/src/privacy.rs), and the
`Debug` impls in `pairing.rs` and `channel.rs`.

## What travels on the wire

Every message is a small **frame**: two bytes of length, one byte saying what kind of frame it
is, then the contents. This is the whole conversation:

| Step | Phone sends | Computer sends | Readable by others? |
|---|---|---|---|
| Say hello | `Hello`: "MB" and the protocol version | | Yes. It reveals only that this is myBoard. |
| Pair (first time only) | `Pair`: SPAKE2 message | `Pair`: SPAKE2 message | Yes, but useless without the code *and* the random numbers |
| | `Confirm`: fingerprint | `Confirm`: fingerprint | Yes, but useless without the secret |
| Connect | `Noise`: handshake 1 | `Noise`: handshake 2 | Yes, but useless without the paired key |
| Use | `Sealed`: your name, keys, pointer, clicks, scrolls, swipes | `Sealed`: pings | **No.** Only the two devices can open these. |

The exact bytes of each frame are in [`core/src/protocol.rs`](../core/src/protocol.rs), and
[`core/tests/protocol.rs`](../core/tests/protocol.rs) pins them down byte for byte, so apps
written in other languages can be checked against the same numbers.

## What this doesn't protect against

Being honest about the limits is part of the promise:

- **Someone on your network can see that two devices are talking**, and roughly how much,
  but not what is typed.
- **A computer that is already compromised** can see what it types, like it can with any
  keyboard.
- **Once your computer types for you**, the keys go to whatever app is in front.
- **Crash logs** that your operating system saves may include part of memory from the moment
  of the crash.

## The building blocks

We didn't invent any cryptography. myBoard uses well-known, published designs through
open-source Rust libraries:

| Job | Design | Library |
|---|---|---|
| Turning the code into a secret | SPAKE2 on Ed25519 | [`spake2`](https://crates.io/crates/spake2) (RustCrypto) |
| Confirmations, deriving the kept key | HMAC-SHA256, HKDF-SHA256 | [`hmac`](https://crates.io/crates/hmac), [`hkdf`](https://crates.io/crates/hkdf) (RustCrypto) |
| The connection handshake | Noise `NNpsk0` with X25519 and BLAKE2s | [`snow`](https://crates.io/crates/snow) |
| Sealing every message | ChaCha20-Poly1305 | through `snow` |

If you spot a security problem, please report it privately with **Report a vulnerability** on
the repository's Security tab rather than in a public issue.
