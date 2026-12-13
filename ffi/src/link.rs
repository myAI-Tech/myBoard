//! `Link`: one connection to a computer, as Swift sees it. Wraps `session::PhoneSession`.
//!
//! The app owns the socket. It calls `startPairing` or `startConnecting` when the socket is
//! ready and writes the bytes that come back, hands every chunk it reads to `receive`, and
//! writes whatever `send` returns. All the protocol and all the cryptography happen in the core.

use crate::Event;
use myboard_core::pairing::{self, PairedKey, PairingCode};
use myboard_core::protocol::Message;
use myboard_core::session::{Ended, PhoneOutput, PhoneSession};
use std::sync::{Arc, Mutex};

/// Why a link couldn't start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum LinkError {
    #[error("The code is 6 digits.")]
    BadCode,
    #[error("The kept key for this computer is damaged. Pair again.")]
    BadKey,
    #[error("This phone couldn't make a random number. Try again.")]
    NoRandomness,
}

/// Why a connection ended, for the app.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Ending {
    /// What to tell the person.
    pub message: String,
    /// The computer no longer knows this phone: delete the kept key, so next time it pairs.
    pub forget_key: bool,
}

impl From<Ended> for Ending {
    fn from(why: Ended) -> Ending {
        Ending { message: why.to_string(), forget_key: why == Ended::NotPaired }
    }
}

/// What happened after some bytes arrived.
#[derive(Debug, Clone, PartialEq, Default, uniffi::Record)]
pub struct LinkNews {
    /// Write these to the socket (may be empty). Write them before acting on `opened`.
    pub write: Vec<u8>,
    /// Pairing worked: keep this key for this computer, in the Keychain.
    pub paired_key: Option<Vec<u8>>,
    /// The channel opened: typing goes through from now on.
    pub opened: bool,
    /// The computer echoed a ping.
    pub pong: bool,
    /// The connection is over, and why. Close the socket.
    pub ended: Option<Ending>,
}

/// One connection's state. Starts empty; `start_pairing` or `start_connecting` fills it.
#[derive(uniffi::Object)]
pub struct Link {
    session: Mutex<Option<PhoneSession>>,
}

#[uniffi::export]
impl Link {
    #[uniffi::constructor]
    pub fn new() -> Arc<Link> {
        Arc::new(Link { session: Mutex::new(None) })
    }

    /// Begin pairing with the code the computer shows. Returns the bytes to write first.
    pub fn start_pairing(&self, code: String, phone_name: String) -> Result<Vec<u8>, LinkError> {
        let code = PairingCode::parse(code.trim()).ok_or(LinkError::BadCode)?;
        let mut entropy = [0u8; pairing::ENTROPY_LEN];
        getrandom::fill(&mut entropy).map_err(|_| LinkError::NoRandomness)?;
        let (session, bytes) = PhoneSession::pair(code, &entropy, &phone_name);
        *self.session.lock().unwrap() = Some(session);
        Ok(bytes)
    }

    /// Connect with the key kept from pairing. Returns the bytes to write first.
    pub fn start_connecting(&self, key: Vec<u8>, phone_name: String) -> Result<Vec<u8>, LinkError> {
        let key: [u8; 32] = key.try_into().map_err(|_| LinkError::BadKey)?;
        let (session, bytes) = PhoneSession::connect(&PairedKey::from_bytes(key), &phone_name);
        *self.session.lock().unwrap() = Some(session);
        Ok(bytes)
    }

    /// Bytes arrived from the computer.
    pub fn receive(&self, bytes: Vec<u8>) -> LinkNews {
        let mut slot = self.session.lock().unwrap();
        let Some(session) = slot.take() else { return LinkNews::default() };
        let (session, outputs) = session.receive(&bytes);
        *slot = Some(session);
        outputs.into_iter().fold(LinkNews::default(), |mut news, o| {
            match o {
                PhoneOutput::Write(b) => news.write.extend(b),
                PhoneOutput::Paired(key) => news.paired_key = Some(key.as_bytes().to_vec()),
                PhoneOutput::Opened => news.opened = true,
                PhoneOutput::Pong => news.pong = true,
                PhoneOutput::Ended(why) => news.ended = Some(why.into()),
            }
            news
        })
    }

    /// Seal an event. Returns the bytes to write, or nothing if the channel isn't open.
    pub fn send(&self, event: Event) -> Option<Vec<u8>> {
        self.send_message(&event.to_message()?)
    }

    /// A keep-alive ping (the computer echoes it, for the round-trip time).
    pub fn ping(&self) -> Option<Vec<u8>> {
        self.send_message(&Message::Ping)
    }

    /// Whether typing goes through now.
    pub fn is_open(&self) -> bool {
        self.session.lock().unwrap().as_ref().is_some_and(PhoneSession::is_open)
    }

    /// The socket closed: why, judged from what the phone was waiting for.
    pub fn hung_up(&self) -> Ending {
        let slot = self.session.lock().unwrap();
        slot.as_ref().map_or(Ended::HungUp, PhoneSession::hung_up).into()
    }
}

impl Link {
    fn send_message(&self, msg: &Message) -> Option<Vec<u8>> {
        let mut slot = self.session.lock().unwrap();
        let (session, bytes) = slot.take()?.send(msg);
        *slot = Some(session);
        bytes
    }
}
