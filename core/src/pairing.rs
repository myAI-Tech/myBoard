//! Pairing: turning the 6-digit code into a strong key that both devices keep.
//!
//! The host shows a code; the person types it on the phone. Both sides then run **SPAKE2**, a
//! password-authenticated key exchange: each sends one message made from the code and a fresh
//! random number, and both end up with the same 32-byte secret only if they used the same
//! code. The code never crosses the network, and (unlike hashing the code into a key) someone
//! who records the exchange can't try the million codes offline: each guess needs a live run
//! against the host, and the host replaces the code after [`MAX_TRIES`] wrong ones.
//!
//! SPAKE2 alone doesn't tell either side whether the other typed the right code; it just
//! gives them different secrets. So each side then sends a **confirmation** (an HMAC of its
//! role under the secret). The host checks the phone's first, so a wrong code is caught before
//! the host reveals anything.
//!
//! What both sides keep is a [`PairedKey`], derived from the secret. Every later connection
//! uses it in [`crate::channel`]; the code is no longer needed.
//!
//! ```text
//! phone                                   host (shows 042917)
//!   start(Phone, code) ── Pair(msg) ────▶ start(Host, code)
//!                      ◀── Pair(msg) ──── finish
//!   finish             ── Confirm ──────▶ check  (wrong code: stop, count the try)
//!   check              ◀── Confirm ──────
//!   keep PairedKey                        keep PairedKey
//! ```
//!
//! Everything here is pure: randomness comes in as an argument (`entropy`), so the apps pick
//! the source (the OS's secure random generator) and tests can use fixed values.

use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity, Password, Spake2};
use std::fmt;

/// SPAKE2's name for the phone's side.
pub const ID_PHONE: &[u8] = b"myboard phone";
/// SPAKE2's name for the host's side.
pub const ID_HOST: &[u8] = b"myboard host";
/// The HKDF "info" string for the kept key: ties it to this protocol and version.
pub const KEY_INFO: &[u8] = b"myboard paired key v2";
/// Wrong codes the host accepts before it shows a new one.
pub const MAX_TRIES: u32 = 5;
/// Bytes of randomness [`start`] needs.
pub const ENTROPY_LEN: usize = 32;

/// A 6-digit pairing code, `000000` to `999999`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairingCode(u32);

impl PairingCode {
    /// Reads a typed code: exactly six ASCII digits.
    pub fn parse(s: &str) -> Option<PairingCode> {
        (s.len() == 6 && s.bytes().all(|b| b.is_ascii_digit())).then(|| PairingCode(s.parse().expect("six digits")))
    }

    /// A code from 32 random bits. Returns `None` (draw again) for the top 0.02% of values, so
    /// every code is exactly equally likely (no modulo bias).
    pub fn from_random(r: u32) -> Option<PairingCode> {
        const LIMIT: u32 = 4_294_000_000; // the largest multiple of 1,000,000 below 2^32
        (r < LIMIT).then_some(PairingCode(r % 1_000_000))
    }

    /// The six digits, leading zeros kept ("042917").
    pub fn digits(self) -> String {
        format!("{:06}", self.0)
    }
}

impl fmt::Display for PairingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.digits())
    }
}

/// The key a phone and a host keep once paired (the phone in its Keychain, one per host; the
/// host one per phone). Its `Debug` output hides the bytes, so it can't leak into a log.
#[derive(Clone, PartialEq, Eq)]
pub struct PairedKey([u8; 32]);

impl PairedKey {
    /// A key read back from storage.
    pub fn from_bytes(bytes: [u8; 32]) -> PairedKey {
        PairedKey(bytes)
    }
    /// The bytes, to store.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Debug for PairedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairedKey(..)")
    }
}

/// Which side of pairing this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Phone,
    Host,
}

impl Role {
    fn label(self) -> &'static [u8] {
        match self {
            Role::Phone => b"phone",
            Role::Host => b"host",
        }
    }
    fn other(self) -> Role {
        match self {
            Role::Phone => Role::Host,
            Role::Host => Role::Phone,
        }
    }
}

/// Why pairing failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PairError {
    #[error("the other side's pairing message is malformed")]
    Malformed,
    #[error("the codes don't match")]
    WrongCode,
}

/// Pairing after [`start`]: waiting for the other side's message.
#[derive(Debug)]
pub struct Started {
    role: Role,
    spake: Spake2<Ed25519Group>,
}

/// Pairing after [`finish`]: both sides have a secret, not yet known to match.
pub struct Agreed {
    role: Role,
    secret: Vec<u8>,
}

impl fmt::Debug for Agreed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Agreed({:?}, ..)", self.role)
    }
}

/// Step 1: begin pairing with the code. Returns the state to keep and the message to send
/// (in a `Pair` frame).
pub fn start(role: Role, code: PairingCode, entropy: &[u8; ENTROPY_LEN]) -> (Started, Vec<u8>) {
    let (password, phone, host) =
        (Password::new(code.digits().as_bytes()), Identity::new(ID_PHONE), Identity::new(ID_HOST));
    let rng = SeededRng::new(entropy);
    let (spake, msg) = match role {
        Role::Phone => Spake2::<Ed25519Group>::start_a_with_rng(&password, &phone, &host, rng),
        Role::Host => Spake2::<Ed25519Group>::start_b_with_rng(&password, &phone, &host, rng),
    };
    (Started { role, spake }, msg)
}

/// Step 2: take the other side's `Pair` message. Succeeds even for a wrong code (the secrets
/// just differ); [`check`] finds that out.
pub fn finish(started: Started, theirs: &[u8]) -> Result<Agreed, PairError> {
    let secret = started.spake.finish(theirs).map_err(|_| PairError::Malformed)?;
    Ok(Agreed { role: started.role, secret })
}

/// Step 3a: this side's confirmation, to send in a `Confirm` frame.
pub fn confirmation(agreed: &Agreed) -> [u8; 32] {
    confirm_mac(&agreed.secret, agreed.role).finalize().into_bytes().into()
}

/// Step 3b: check the other side's confirmation. On success, returns the key to keep.
/// The check takes constant time (no timing hints about how much of it was right).
pub fn check(agreed: &Agreed, theirs: &[u8]) -> Result<PairedKey, PairError> {
    confirm_mac(&agreed.secret, agreed.role.other()).verify_slice(theirs).map_err(|_| PairError::WrongCode)?;
    let mut key = [0u8; 32];
    Hkdf::<Sha256>::new(None, &agreed.secret)
        .expand(KEY_INFO, &mut key)
        .expect("32 bytes is a valid HKDF-SHA256 output length");
    Ok(PairedKey(key))
}

/// The host's rule for wrong codes: given how many have failed so far, the new count and
/// whether to show a new code now (which also resets the count).
pub fn after_wrong_code(failures: u32) -> (u32, bool) {
    let n = failures + 1;
    if n >= MAX_TRIES { (0, true) } else { (n, false) }
}

type HmacSha256 = Hmac<Sha256>;

/// HMAC-SHA256(secret, "confirm " || role).
fn confirm_mac(secret: &[u8], role: Role) -> HmacSha256 {
    let mut m = HmacSha256::new_from_slice(secret).expect("HMAC takes a key of any length");
    m.update(b"confirm ");
    m.update(role.label());
    m
}

/// A random-number source made from the caller's entropy, because SPAKE2 asks for a generator,
/// not bytes. It hands out SHA-256(entropy || counter) blocks, so it never runs out.
struct SeededRng {
    seed: [u8; ENTROPY_LEN],
    counter: u64,
}

impl SeededRng {
    fn new(seed: &[u8; ENTROPY_LEN]) -> SeededRng {
        SeededRng { seed: *seed, counter: 0 }
    }
}

impl rand_core::RngCore for SeededRng {
    fn next_u32(&mut self) -> u32 {
        rand_core::impls::next_u32_via_fill(self)
    }
    fn next_u64(&mut self) -> u64 {
        rand_core::impls::next_u64_via_fill(self)
    }
    fn fill_bytes(&mut self, dest: &mut [u8]) {
        for chunk in dest.chunks_mut(32) {
            let block = Sha256::new().chain_update(self.seed).chain_update(self.counter.to_be_bytes()).finalize();
            chunk.copy_from_slice(&block[..chunk.len()]);
            self.counter += 1;
        }
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), rand_core::Error> {
        self.fill_bytes(dest);
        Ok(())
    }
}

/// Only for SPAKE2, and only ever fed real randomness by the apps.
impl rand_core::CryptoRng for SeededRng {}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(s: &str) -> PairingCode {
        PairingCode::parse(s).unwrap()
    }

    /// Runs the whole exchange; returns what each side ends with.
    fn pair(phone_code: &str, host_code: &str) -> (Result<PairedKey, PairError>, Result<PairedKey, PairError>) {
        let (phone, to_host) = start(Role::Phone, code(phone_code), &[1; 32]);
        let (host, to_phone) = start(Role::Host, code(host_code), &[2; 32]);
        let (phone, host) = (finish(phone, &to_phone).unwrap(), finish(host, &to_host).unwrap());
        let host_key = check(&host, &confirmation(&phone));
        // The host only confirms back if the phone's confirmation was right.
        let phone_key = match host_key {
            Ok(_) => check(&phone, &confirmation(&host)),
            Err(e) => Err(e),
        };
        (phone_key, host_key)
    }

    #[test]
    fn codes_parse_and_print_with_leading_zeros() {
        assert_eq!(PairingCode::parse("004211").map(PairingCode::digits), Some("004211".into()));
        assert_eq!(PairingCode::parse("12345"), None);
        assert_eq!(PairingCode::parse("12a456"), None);
        assert_eq!(PairingCode::parse("１２３４５６"), None); // full-width digits aren't ASCII
        assert_eq!(PairingCode::from_random(42).map(|c| c.to_string()), Some("000042".into()));
        assert_eq!(PairingCode::from_random(u32::MAX), None);
    }

    #[test]
    fn the_same_code_gives_both_sides_the_same_key() {
        let (phone, host) = pair("042917", "042917");
        assert_eq!(phone.unwrap(), host.unwrap());
    }

    #[test]
    fn a_wrong_code_is_caught_by_the_host_first() {
        let (phone, host) = pair("042917", "042918");
        assert_eq!(host, Err(PairError::WrongCode));
        assert_eq!(phone, Err(PairError::WrongCode));
    }

    #[test]
    fn a_side_can_not_pass_off_the_others_confirmation() {
        let (phone, to_host) = start(Role::Phone, code("111111"), &[1; 32]);
        let (host, to_phone) = start(Role::Host, code("111111"), &[2; 32]);
        let (phone, host) = (finish(phone, &to_phone).unwrap(), finish(host, &to_host).unwrap());
        // Echoing the phone's own confirmation back to it fails.
        assert_eq!(check(&phone, &confirmation(&phone)), Err(PairError::WrongCode));
        assert!(check(&phone, &confirmation(&host)).is_ok());
    }

    #[test]
    fn different_randomness_gives_a_different_key() {
        let run = |e: u8| {
            let (p, to_host) = start(Role::Phone, code("123456"), &[e; 32]);
            let (h, to_phone) = start(Role::Host, code("123456"), &[e + 1; 32]);
            let (p, h) = (finish(p, &to_phone).unwrap(), finish(h, &to_host).unwrap());
            check(&p, &confirmation(&h)).unwrap()
        };
        assert_eq!(run(1), run(1), "same randomness, same result: the functions are pure");
        assert_ne!(run(1), run(5));
    }

    #[test]
    fn junk_and_a_reflected_message_are_refused() {
        let (phone, to_host) = start(Role::Phone, code("123456"), &[1; 32]);
        assert_eq!(finish(phone, &[0u8; 5]).unwrap_err(), PairError::Malformed);
        // The phone's own message sent back to it is marked as the phone's side.
        let (phone, _) = start(Role::Phone, code("123456"), &[1; 32]);
        assert_eq!(finish(phone, &to_host).unwrap_err(), PairError::Malformed);
    }

    #[test]
    fn the_host_replaces_the_code_after_five_wrong_tries() {
        let counts: Vec<(u32, bool)> =
            (0..5).scan(0, |n, _| Some(after_wrong_code(*n)).inspect(|r| *n = r.0)).collect();
        assert_eq!(counts, vec![(1, false), (2, false), (3, false), (4, false), (0, true)]);
    }

    #[test]
    fn keys_hide_their_bytes_in_debug_output() {
        let (phone, _) = pair("000000", "000000");
        assert_eq!(format!("{:?}", phone.unwrap()), "PairedKey(..)");
        let (started, _) = start(Role::Phone, code("000000"), &[1; 32]);
        assert!(!format!("{started:?}").contains("000000"));
    }
}
