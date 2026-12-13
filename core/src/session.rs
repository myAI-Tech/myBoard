//! One connection from start to end, on each side, as a pure state machine.
//!
//! [`pairing`] and [`channel`] are the building blocks; this module puts them in order so the
//! apps don't have to. Each app only moves bytes: it hands whatever arrives on the socket to
//! [`PhoneSession::receive`] or [`HostSession::receive`] and does what comes back (write these
//! bytes, keep this key, type this key press, close). No sockets, threads or clocks in here, so
//! a whole conversation is tested as plain data (`core/tests/session.rs`).
//!
//! ```text
//! phone                                          host
//!   Hello ─────────────────────────────────────▶ (checks the version)
//!   first time only:
//!     Pair ────────────────────────────────────▶
//!          ◀──────────────────────────────────── Pair
//!     Confirm ─────────────────────────────────▶ (wrong code: hangs up)
//!          ◀──────────────────────────────────── Confirm      both keep the key
//!   every time:
//!     Noise ───────────────────────────────────▶ (tries each kept key)
//!          ◀──────────────────────────────────── Noise
//!   Sealed(Name), Sealed(Key), Sealed(Ping) ...▶
//!          ◀──────────────────────────────────── Sealed(Ping) (the echo)
//! ```
//!
//! Pairing and connecting share one connection: once both sides keep the new key, the phone
//! goes straight on to the Noise handshake with it.
//!
//! The host never answers a wrong code: it just hangs up. The phone knows what it was waiting
//! for when the line went dead, so [`PhoneSession::hung_up`] still names the reason.
//!
//! Both sessions are taken **by value** and handed back, like [`channel::seal`]: the old one
//! can't be used again by mistake, and a session that has [`Ended`] stays ended.

use crate::channel::{self, Channel, PhoneHandshake};
use crate::pairing::{self, Agreed, PairedKey, PairingCode, Role, Started};
use crate::privacy;
use crate::protocol::{self, DecodeError, Message, VersionError};

/// Why a session ended. The `Display` text is written for the person using the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Ended {
    #[error("The other side speaks a different version of myBoard. Update both apps.")]
    Version(VersionError),
    #[error("The computer isn't showing a pairing code. Ask it for a new code and try again.")]
    NotPairing,
    #[error("That code didn't match. Check the code on the computer and try again.")]
    WrongCode,
    #[error("The computer doesn't know this phone. Pair again with a new code.")]
    NotPaired,
    #[error("A message didn't open, so the connection was closed to be safe.")]
    Broken,
    #[error("The other side sent something out of order, so the connection was closed.")]
    Unexpected,
    #[error("The other side sent bytes that aren't myBoard frames.")]
    Garbled,
    #[error("The connection closed.")]
    HungUp,
}

/// Splits what has arrived into whole frames, keeping a partial frame for next time. Frames of
/// a kind this build doesn't know are skipped (see the protocol's notes on versions).
fn whole_frames(inbox: &[u8]) -> (Vec<Result<Message, DecodeError>>, Vec<u8>) {
    let (frames, rest) = protocol::split(inbox);
    let known = frames.into_iter().filter(|f| !matches!(f, Err(DecodeError::UnknownKind(_)))).collect();
    (known, rest.to_vec())
}

/// A sealed frame, ready to write.
fn sealed_bytes(ch: Channel, msg: &Message) -> Result<(Channel, Vec<u8>), Ended> {
    let (ch, sealed) = channel::seal(ch, msg).map_err(|_| Ended::Broken)?;
    Ok((ch, protocol::encode(&sealed)))
}

// ---------------------------------------------------------------------------------------------
// The phone
// ---------------------------------------------------------------------------------------------

/// What the phone's app does after a step.
#[derive(Debug, Clone, PartialEq)]
pub enum PhoneOutput {
    /// Write these bytes to the socket.
    Write(Vec<u8>),
    /// Pairing worked: keep this key for this computer (in the Keychain).
    Paired(PairedKey),
    /// The channel is open: typing goes through from now on.
    Opened,
    /// The computer echoed a ping (for the round-trip time).
    Pong,
    /// The session is over: close the socket and show why.
    Ended(Ended),
}

/// Where the phone is in the conversation. (One per connection, so the size of the biggest
/// stage doesn't matter.)
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
enum PhoneStage {
    /// Sent Hello and Pair; waiting for the computer's Pair.
    Pairing(Started),
    /// Sent Confirm; waiting for the computer's Confirm.
    Confirming(Agreed),
    /// Sent the first Noise message; waiting for the answer.
    Handshaking(PhoneHandshake),
    Open(Channel),
    Ended(Ended),
}

/// The phone's side of one connection.
#[derive(Debug)]
pub struct PhoneSession {
    stage: PhoneStage,
    /// Bytes that arrived but don't make a whole frame yet.
    inbox: Vec<u8>,
    /// The phone's name, sent sealed as soon as the channel opens.
    name: String,
}

impl PhoneSession {
    /// A first connection: pair with the code the computer shows. Returns the session and the
    /// bytes to write as soon as the socket is ready. `entropy` comes from the OS's secure
    /// random generator (see [`pairing::start`]).
    pub fn pair(code: PairingCode, entropy: &[u8; pairing::ENTROPY_LEN], name: &str) -> (PhoneSession, Vec<u8>) {
        let (started, msg) = pairing::start(Role::Phone, code, entropy);
        let bytes = [hello(), protocol::encode(&Message::Pair { msg })].concat();
        (PhoneSession::begin(PhoneStage::Pairing(started), name), bytes)
    }

    /// A later connection, with the key kept from pairing.
    pub fn connect(key: &PairedKey, name: &str) -> (PhoneSession, Vec<u8>) {
        let (hs, msg) = channel::phone_start(key);
        let bytes = [hello(), protocol::encode(&Message::Noise { msg })].concat();
        (PhoneSession::begin(PhoneStage::Handshaking(hs), name), bytes)
    }

    fn begin(stage: PhoneStage, name: &str) -> PhoneSession {
        PhoneSession { stage, inbox: Vec::new(), name: name.to_string() }
    }

    /// Whether typing goes through now.
    pub fn is_open(&self) -> bool {
        matches!(self.stage, PhoneStage::Open(_))
    }

    /// Bytes arrived from the computer. Returns the next session and what to do.
    pub fn receive(self, bytes: &[u8]) -> (PhoneSession, Vec<PhoneOutput>) {
        let inbox = [self.inbox.as_slice(), bytes].concat();
        let (frames, rest) = whole_frames(&inbox);
        let start = (PhoneSession { inbox: rest, ..self }, Vec::new());
        frames.into_iter().fold(start, |(session, mut out), frame| {
            if matches!(session.stage, PhoneStage::Ended(_)) {
                return (session, out); // Ended: ignore the rest.
            }
            let (session, more) = match frame {
                Ok(msg) => session.step(msg),
                Err(_) => session.end(Ended::Garbled),
            };
            out.extend(more);
            (session, out)
        })
    }

    /// Seals a message for the computer. Returns the bytes to write, or `None` when the channel
    /// isn't open (nothing you type ever leaves the phone before it is).
    pub fn send(self, msg: &Message) -> (PhoneSession, Option<Vec<u8>>) {
        match self.stage {
            PhoneStage::Open(ch) => match sealed_bytes(ch, msg) {
                Ok((ch, bytes)) => (PhoneSession { stage: PhoneStage::Open(ch), ..self }, Some(bytes)),
                Err(why) => (PhoneSession { stage: PhoneStage::Ended(why), ..self }, None),
            },
            stage => (PhoneSession { stage, ..self }, None),
        }
    }

    /// The socket closed. Why, from what the phone was waiting for: a computer that hangs up
    /// right after our confirmation means the code was wrong.
    pub fn hung_up(&self) -> Ended {
        match self.stage {
            PhoneStage::Pairing(_) => Ended::NotPairing,
            PhoneStage::Confirming(_) => Ended::WrongCode,
            PhoneStage::Handshaking(_) => Ended::NotPaired,
            PhoneStage::Open(_) => Ended::HungUp,
            PhoneStage::Ended(why) => why,
        }
    }

    fn end(self, why: Ended) -> (PhoneSession, Vec<PhoneOutput>) {
        (PhoneSession { stage: PhoneStage::Ended(why), ..self }, vec![PhoneOutput::Ended(why)])
    }

    fn at(self, stage: PhoneStage) -> PhoneSession {
        PhoneSession { stage, ..self }
    }

    /// One whole frame from the computer.
    fn step(mut self, msg: Message) -> (PhoneSession, Vec<PhoneOutput>) {
        // Take the stage out to move its state into the next one (a placeholder sits there
        // meanwhile; every branch puts a real stage back).
        let stage = std::mem::replace(&mut self.stage, PhoneStage::Ended(Ended::Unexpected));
        match (stage, msg) {
            // The computer's SPAKE2 message: answer with our confirmation.
            (PhoneStage::Pairing(started), Message::Pair { msg }) => match pairing::finish(started, &msg) {
                Ok(agreed) => {
                    let write = protocol::encode(&Message::Confirm { proof: pairing::confirmation(&agreed) });
                    (self.at(PhoneStage::Confirming(agreed)), vec![PhoneOutput::Write(write)])
                }
                Err(_) => self.end(Ended::Garbled),
            },
            // The computer's confirmation: keep the key and go straight on to the channel.
            (PhoneStage::Confirming(agreed), Message::Confirm { proof }) => match pairing::check(&agreed, &proof) {
                Ok(key) => {
                    let (hs, msg) = channel::phone_start(&key);
                    let write = protocol::encode(&Message::Noise { msg });
                    (self.at(PhoneStage::Handshaking(hs)), vec![PhoneOutput::Paired(key), PhoneOutput::Write(write)])
                }
                Err(_) => self.end(Ended::WrongCode),
            },
            // The answer to our Noise message: the channel is open. Our name goes first.
            (PhoneStage::Handshaking(hs), Message::Noise { msg }) => match channel::phone_finish(hs, &msg) {
                Ok(ch) => match sealed_bytes(ch, &Message::Name { name: self.name.clone() }) {
                    Ok((ch, write)) => {
                        (self.at(PhoneStage::Open(ch)), vec![PhoneOutput::Write(write), PhoneOutput::Opened])
                    }
                    Err(why) => self.end(why),
                },
                Err(_) => self.end(Ended::NotPaired),
            },
            // Once open, only sealed frames. The computer only ever sends ping echoes.
            (PhoneStage::Open(ch), Message::Sealed { bytes }) => match channel::open(ch, &bytes) {
                Ok((ch, Message::Ping)) => (self.at(PhoneStage::Open(ch)), vec![PhoneOutput::Pong]),
                Ok((ch, _)) => (self.at(PhoneStage::Open(ch)), Vec::new()),
                Err(_) => self.end(Ended::Broken),
            },
            (_, _) => self.end(Ended::Unexpected),
        }
    }
}

/// The phone's Hello frame.
fn hello() -> Vec<u8> {
    protocol::encode(&Message::Hello { version: protocol::VERSION })
}

// ---------------------------------------------------------------------------------------------
// The host (the computer)
// ---------------------------------------------------------------------------------------------

/// What the host's app does after a step.
#[derive(Debug, Clone, PartialEq)]
pub enum HostOutput {
    /// Write these bytes to the socket.
    Write(Vec<u8>),
    /// A new phone paired: keep this key. The pairing code has done its job: retire it.
    Paired(PairedKey),
    /// A phone typed the wrong code: count it ([`pairing::after_wrong_code`]).
    WrongCode,
    /// The channel is open, with the kept key at this index.
    Opened(usize),
    /// The phone said its name.
    Named(String),
    /// Something to type or point: post it to the OS. Only ever a sealed, opened event.
    Input(Message),
    /// The session is over: close the socket.
    Ended(Ended),
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
enum HostStage {
    /// Waiting for the phone's Hello.
    Hello,
    /// Waiting for Pair (a new phone) or Noise (a paired one).
    Start,
    /// Sent our Pair; waiting for the phone's confirmation.
    Confirming(Agreed),
    Open(Channel),
    Ended(Ended),
}

/// The host's side of one connection.
#[derive(Debug)]
pub struct HostSession {
    stage: HostStage,
    inbox: Vec<u8>,
    /// Every phone paired so far.
    keys: Vec<PairedKey>,
    /// The code on screen, if the host is pairing. Used once at most.
    code: Option<PairingCode>,
    /// Fresh randomness for this connection's SPAKE2 (from the OS).
    entropy: [u8; pairing::ENTROPY_LEN],
}

impl HostSession {
    /// A new connection. `keys`: the paired phones; `code`: the code on screen, if pairing.
    pub fn new(keys: Vec<PairedKey>, code: Option<PairingCode>, entropy: [u8; pairing::ENTROPY_LEN]) -> HostSession {
        HostSession { stage: HostStage::Hello, inbox: Vec::new(), keys, code, entropy }
    }

    pub fn is_open(&self) -> bool {
        matches!(self.stage, HostStage::Open(_))
    }

    /// Why the session ended, if it has.
    pub fn ended(&self) -> Option<Ended> {
        match self.stage {
            HostStage::Ended(why) => Some(why),
            _ => None,
        }
    }

    /// Bytes arrived from the phone. Returns the next session and what to do.
    pub fn receive(self, bytes: &[u8]) -> (HostSession, Vec<HostOutput>) {
        let inbox = [self.inbox.as_slice(), bytes].concat();
        let (frames, rest) = whole_frames(&inbox);
        let start = (HostSession { inbox: rest, ..self }, Vec::new());
        frames.into_iter().fold(start, |(session, mut out), frame| {
            if matches!(session.stage, HostStage::Ended(_)) {
                return (session, out);
            }
            let (session, more) = match frame {
                Ok(msg) => session.step(msg),
                Err(_) => session.end(Ended::Garbled),
            };
            out.extend(more);
            (session, out)
        })
    }

    fn end(self, why: Ended) -> (HostSession, Vec<HostOutput>) {
        (HostSession { stage: HostStage::Ended(why), ..self }, vec![HostOutput::Ended(why)])
    }

    fn at(self, stage: HostStage) -> HostSession {
        HostSession { stage, ..self }
    }

    /// One whole frame from the phone.
    fn step(mut self, msg: Message) -> (HostSession, Vec<HostOutput>) {
        // An event in the clear is never acted on, whoever sent it, at any stage.
        if !privacy::accept_in_the_clear(&msg) {
            return (self, Vec::new());
        }
        let stage = std::mem::replace(&mut self.stage, HostStage::Hello);
        match (stage, msg) {
            (HostStage::Hello, Message::Hello { version }) => match protocol::check_version(version) {
                Ok(()) => (self.at(HostStage::Start), Vec::new()),
                Err(e) => self.end(Ended::Version(e)),
            },
            // A new phone: answer its SPAKE2 message with ours (only while showing a code).
            (HostStage::Start, Message::Pair { msg }) => {
                let Some(code) = self.code.take() else { return self.end(Ended::NotPairing) };
                let (started, ours) = pairing::start(Role::Host, code, &self.entropy);
                match pairing::finish(started, &msg) {
                    Ok(agreed) => {
                        let write = protocol::encode(&Message::Pair { msg: ours });
                        (self.at(HostStage::Confirming(agreed)), vec![HostOutput::Write(write)])
                    }
                    Err(_) => self.end(Ended::Garbled),
                }
            }
            // The phone's confirmation, checked before we reveal ours. Wrong: hang up.
            (HostStage::Confirming(agreed), Message::Confirm { proof }) => match pairing::check(&agreed, &proof) {
                Ok(key) => {
                    let write = protocol::encode(&Message::Confirm { proof: pairing::confirmation(&agreed) });
                    self.keys.push(key.clone());
                    (self.at(HostStage::Start), vec![HostOutput::Write(write), HostOutput::Paired(key)])
                }
                Err(_) => {
                    let (s, out) = self.end(Ended::WrongCode);
                    (s, [vec![HostOutput::WrongCode], out].concat())
                }
            },
            // A paired phone: find its key and open the channel.
            (HostStage::Start, Message::Noise { msg }) => match channel::host_accept(&self.keys, &msg) {
                Ok((which, ch, answer)) => {
                    let write = protocol::encode(&Message::Noise { msg: answer });
                    (self.at(HostStage::Open(ch)), vec![HostOutput::Write(write), HostOutput::Opened(which)])
                }
                Err(_) => self.end(Ended::NotPaired),
            },
            (HostStage::Open(ch), Message::Sealed { bytes }) => match channel::open(ch, &bytes) {
                // Echo pings so the phone can time the round trip.
                Ok((ch, Message::Ping)) => match sealed_bytes(ch, &Message::Ping) {
                    Ok((ch, write)) => (self.at(HostStage::Open(ch)), vec![HostOutput::Write(write)]),
                    Err(why) => self.end(why),
                },
                Ok((ch, Message::Name { name })) => (self.at(HostStage::Open(ch)), vec![HostOutput::Named(name)]),
                Ok((ch, event)) => (self.at(HostStage::Open(ch)), vec![HostOutput::Input(event)]),
                Err(_) => self.end(Ended::Broken),
            },
            (_, _) => self.end(Ended::Unexpected),
        }
    }
}
