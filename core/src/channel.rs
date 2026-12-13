//! The encrypted channel: what every connection runs once a phone and a host are paired.
//!
//! **Handshake.** The two sides run the Noise protocol framework's `NNpsk0` pattern
//! ([`PATTERN`]) with the [`PairedKey`] as its pre-shared key. Each side makes a fresh,
//! throwaway key pair for this connection only, so even if a paired key leaks later, recorded
//! old sessions stay unreadable (forward secrecy). Only a side that holds the paired key can
//! finish the handshake. It is two messages, each carried in a `Noise` frame:
//!
//! ```text
//! phone                                    host (holds a key per paired phone)
//!   phone_start(key) ── Noise(msg1) ─────▶ host_accept(keys)  (tries each key)
//!   phone_finish     ◀── Noise(msg2) ─────
//!   Channel                                Channel
//! ```
//!
//! **Sealed frames.** After the handshake, every message is a whole frame
//! ([`crate::protocol::encode`]) encrypted and authenticated with ChaCha20-Poly1305, inside a
//! `Sealed` frame ([`seal`], [`open`]). Each direction counts its frames, and the count is the
//! encryption nonce. TCP delivers in order, so the receiver expects exactly the next number: a
//! frame that was changed, replayed, dropped or reordered doesn't open, and the connection
//! ends. [`seal`] and [`open`] take the [`Channel`] by value and hand back the next one, so a
//! failed `open` leaves nothing to carry on with.
//!
//! The one impurity: Noise makes its throwaway key pairs from the operating system's random
//! number generator, inside the `snow` crate.

use crate::pairing::PairedKey;
use crate::protocol::{self, Message};
use snow::{Builder, HandshakeState, StatelessTransportState};
use std::fmt;

/// The Noise protocol name: the `NNpsk0` pattern, X25519 key agreement, ChaCha20-Poly1305
/// encryption, BLAKE2s hashing.
pub const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
/// Mixed into the handshake, so it only succeeds between two builds of this protocol version.
pub const PROLOGUE: &[u8] = b"myboard channel v2";
/// Bytes the authentication tag adds to every sealed frame.
pub const TAG_LEN: usize = 16;

/// Why the channel failed. Every one of these ends the connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ChannelError {
    #[error("the handshake failed (not paired, or a different key)")]
    Handshake,
    #[error("a sealed frame didn't open (changed, replayed, reordered or the wrong key)")]
    Open,
    #[error("a sealed frame held something that isn't allowed inside one")]
    NotSealable,
    #[error("a sealed frame held bytes that aren't a frame")]
    Garbled,
    #[error("the frame is too big to seal")]
    TooBig,
}

/// The phone's half-done handshake, between [`phone_start`] and [`phone_finish`].
pub struct PhoneHandshake(HandshakeState);

impl fmt::Debug for PhoneHandshake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PhoneHandshake(..)")
    }
}

/// An open channel: the session keys and how many frames each way so far.
pub struct Channel {
    transport: StatelessTransportState,
    sent: u64,
    received: u64,
}

impl fmt::Debug for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Channel {{ sent: {}, received: {} }}", self.sent, self.received)
    }
}

fn builder(key: &PairedKey) -> Builder<'_> {
    Builder::new(PATTERN.parse().expect("PATTERN is a valid Noise name"))
        .psk(0, key.as_bytes())
        .expect("NNpsk0 has a PSK at position 0")
        .prologue(PROLOGUE)
        .expect("the prologue is set once")
}

/// The phone's step 1: start the handshake with the key for this host. Returns the state to
/// keep and the first message (send it in a `Noise` frame).
pub fn phone_start(key: &PairedKey) -> (PhoneHandshake, Vec<u8>) {
    let mut hs = builder(key).build_initiator().expect("a fully configured NNpsk0 initiator");
    let mut buf = [0u8; protocol::MAX_NOISE];
    let n = hs.write_message(&[], &mut buf).expect("the first NNpsk0 message fits");
    (PhoneHandshake(hs), buf[..n].to_vec())
}

/// The phone's step 2: take the host's answer. The channel is open.
pub fn phone_finish(PhoneHandshake(mut hs): PhoneHandshake, msg2: &[u8]) -> Result<Channel, ChannelError> {
    let mut payload = [0u8; protocol::MAX_NOISE];
    hs.read_message(msg2, &mut payload).map_err(|_| ChannelError::Handshake)?;
    open_channel(hs)
}

/// The host's only step: given the keys of every paired phone and the phone's first message,
/// find the key that opens it. Returns which key matched, the open channel and the answer to
/// send (in a `Noise` frame). Fails if no key matches: that phone isn't paired.
pub fn host_accept(keys: &[PairedKey], msg1: &[u8]) -> Result<(usize, Channel, Vec<u8>), ChannelError> {
    keys.iter()
        .enumerate()
        .find_map(|(i, key)| respond(key, msg1).map(|(ch, msg2)| (i, ch, msg2)))
        .ok_or(ChannelError::Handshake)
}

/// The host's handshake with one key: `None` if the phone's message doesn't open with it.
fn respond(key: &PairedKey, msg1: &[u8]) -> Option<(Channel, Vec<u8>)> {
    let mut hs = builder(key).build_responder().expect("a fully configured NNpsk0 responder");
    let mut payload = [0u8; protocol::MAX_NOISE];
    hs.read_message(msg1, &mut payload).ok()?;
    let mut buf = [0u8; protocol::MAX_NOISE];
    let n = hs.write_message(&[], &mut buf).ok()?;
    Some((open_channel(hs).ok()?, buf[..n].to_vec()))
}

fn open_channel(hs: HandshakeState) -> Result<Channel, ChannelError> {
    let transport = hs.into_stateless_transport_mode().map_err(|_| ChannelError::Handshake)?;
    Ok(Channel { transport, sent: 0, received: 0 })
}

/// Encrypts a message. Returns the next channel and the `Sealed` frame to send. Only messages
/// that [travel sealed](Message::travels_sealed) can be sealed.
pub fn seal(ch: Channel, msg: &Message) -> Result<(Channel, Message), ChannelError> {
    if !msg.travels_sealed() {
        return Err(ChannelError::NotSealable);
    }
    let plain = protocol::encode(msg);
    if plain.len() + TAG_LEN > protocol::MAX_SEALED {
        return Err(ChannelError::TooBig);
    }
    let mut out = vec![0u8; plain.len() + TAG_LEN];
    let n = ch.transport.write_message(ch.sent, &plain, &mut out).map_err(|_| ChannelError::TooBig)?;
    out.truncate(n);
    Ok((Channel { sent: ch.sent + 1, ..ch }, Message::Sealed { bytes: out }))
}

/// Decrypts the body of a `Sealed` frame. Returns the next channel and the message inside.
/// Any error means the connection must end; the channel is gone.
pub fn open(ch: Channel, sealed: &[u8]) -> Result<(Channel, Message), ChannelError> {
    let mut plain = vec![0u8; sealed.len()];
    let n = ch.transport.read_message(ch.received, sealed, &mut plain).map_err(|_| ChannelError::Open)?;
    let msg = protocol::decode(&plain[..n]).map_err(|_| ChannelError::Garbled)?;
    if !msg.travels_sealed() {
        return Err(ChannelError::NotSealable);
    }
    Ok((Channel { received: ch.received + 1, ..ch }, msg))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Modifiers;

    fn key(b: u8) -> PairedKey {
        PairedKey::from_bytes([b; 32])
    }

    /// A phone with key `phone` connecting to a host that knows `host_keys`.
    fn connect(phone: &PairedKey, host_keys: &[PairedKey]) -> Result<(Channel, Channel), ChannelError> {
        let (hs, msg1) = phone_start(phone);
        let (_, host, msg2) = host_accept(host_keys, &msg1)?;
        Ok((phone_finish(hs, &msg2)?, host))
    }

    fn body(sealed: Message) -> Vec<u8> {
        match sealed {
            Message::Sealed { bytes } => bytes,
            other => panic!("{other:?}"),
        }
    }

    const A: Message = Message::Key { usage: 0x04, mods: Modifiers::NONE, down: true };

    #[test]
    fn a_paired_phone_connects_and_messages_go_both_ways() {
        let (phone, host) = connect(&key(1), &[key(9), key(1)]).unwrap();
        let (phone, s1) = seal(phone, &A).unwrap();
        let (phone, s2) = seal(phone, &Message::Pointer { dx: 1.5, dy: -2.0 }).unwrap();
        let (host, m1) = open(host, &body(s1)).unwrap();
        let (host, m2) = open(host, &body(s2)).unwrap();
        assert_eq!((m1, m2), (A, Message::Pointer { dx: 1.5, dy: -2.0 }));
        // The host can answer too (pings), with its own count.
        let (_, back) = seal(host, &Message::Ping).unwrap();
        assert_eq!(open(phone, &body(back)).unwrap().1, Message::Ping);
    }

    #[test]
    fn the_host_says_which_phone_it_is() {
        let (_, msg1) = phone_start(&key(3));
        let (i, _, _) = host_accept(&[key(1), key(2), key(3)], &msg1).unwrap();
        assert_eq!(i, 2);
    }

    #[test]
    fn an_unpaired_phone_can_not_connect() {
        assert_eq!(connect(&key(1), &[key(2), key(3)]).unwrap_err(), ChannelError::Handshake);
        assert_eq!(connect(&key(1), &[]).unwrap_err(), ChannelError::Handshake);
    }

    #[test]
    fn sealed_frames_hide_what_was_typed() {
        let (phone, _) = connect(&key(1), &[key(1)]).unwrap();
        let plain = protocol::encode(&A);
        let sealed = body(seal(phone, &A).unwrap().1);
        assert_eq!(sealed.len(), plain.len() + TAG_LEN);
        assert!(!sealed.windows(plain.len()).any(|w| w == plain.as_slice()));
    }

    #[test]
    fn the_same_key_sealed_twice_looks_different() {
        let (phone, _) = connect(&key(1), &[key(1)]).unwrap();
        let (phone, s1) = seal(phone, &A).unwrap();
        let (_, s2) = seal(phone, &A).unwrap();
        assert_ne!(s1, s2);
    }

    #[test]
    fn a_changed_frame_does_not_open() {
        let (phone, host) = connect(&key(1), &[key(1)]).unwrap();
        let mut s = body(seal(phone, &A).unwrap().1);
        s[0] ^= 1;
        assert_eq!(open(host, &s).unwrap_err(), ChannelError::Open);
    }

    #[test]
    fn a_replayed_frame_does_not_open() {
        let (phone, host) = connect(&key(1), &[key(1)]).unwrap();
        let s = body(seal(phone, &A).unwrap().1);
        let (host, _) = open(host, &s).unwrap();
        assert_eq!(open(host, &s).unwrap_err(), ChannelError::Open);
    }

    #[test]
    fn reordered_or_dropped_frames_do_not_open() {
        let (phone, host) = connect(&key(1), &[key(1)]).unwrap();
        let (phone, _first) = seal(phone, &A).unwrap();
        let (_, second) = seal(phone, &A).unwrap();
        assert_eq!(open(host, &body(second)).unwrap_err(), ChannelError::Open);
    }

    #[test]
    fn a_frame_from_another_session_does_not_open() {
        // Same paired key, two connections: each has its own session keys.
        let (phone1, _) = connect(&key(1), &[key(1)]).unwrap();
        let (_, host2) = connect(&key(1), &[key(1)]).unwrap();
        let s = body(seal(phone1, &A).unwrap().1);
        assert_eq!(open(host2, &s).unwrap_err(), ChannelError::Open);
    }

    #[test]
    fn the_host_can_not_read_its_own_frames_back() {
        let (_, host) = connect(&key(1), &[key(1)]).unwrap();
        let (host, s) = seal(host, &A).unwrap();
        assert_eq!(open(host, &body(s)).unwrap_err(), ChannelError::Open);
    }

    #[test]
    fn handshake_frames_are_never_sealed() {
        for m in [Message::Hello { version: 2 }, Message::Noise { msg: vec![1] }, Message::Sealed { bytes: vec![1] }] {
            let (phone, _) = connect(&key(1), &[key(1)]).unwrap();
            assert_eq!(seal(phone, &m).unwrap_err(), ChannelError::NotSealable);
        }
    }

    #[test]
    fn junk_in_a_handshake_is_refused() {
        assert_eq!(host_accept(&[key(1)], &[0u8; 3]).unwrap_err(), ChannelError::Handshake);
        assert_eq!(host_accept(&[key(1)], &[0u8; 48]).unwrap_err(), ChannelError::Handshake);
        let (hs, _) = phone_start(&key(1));
        assert_eq!(phone_finish(hs, &[0u8; 48]).unwrap_err(), ChannelError::Handshake);
    }

    #[test]
    fn debug_output_shows_no_keys() {
        let (phone, _) = connect(&key(1), &[key(1)]).unwrap();
        assert_eq!(format!("{phone:?}"), "Channel { sent: 0, received: 0 }");
    }
}
