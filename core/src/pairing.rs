//! Pairing: proving both ends know the 6-digit code, and turning it into a shared key.
//!
//! The host shows a code. The phone sends a random nonce (in `Hello`), the host answers with
//! its own. Both turn code + nonces into a 256-bit pre-shared key ([`derive_psk`], HKDF-SHA256).
//! The phone proves it has the key with an HMAC ([`proof`] with [`Role::Phone`]); the host
//! checks it ([`verify`]) and proves itself back ([`Role::Host`]). The code never crosses the
//! network.
//!
//! Everything here is pure: randomness comes in as arguments, so the apps pick the source (the
//! OS's secure random generator) and tests can use fixed values.
//!
//! **Known limit** (carried over from the Duo Keys prototype): someone who records a handshake
//! could try all million codes offline. Hosts change the code after 5 wrong tries; a PAKE
//! (such as SPAKE2) is the planned upgrade.

use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::fmt;

/// The HKDF "info" string: ties the key to this protocol and version.
pub const INFO: &[u8] = b"myboard pairing v1";

/// A nonce, as carried in `Hello` and the host's answer.
pub type Nonce = [u8; crate::protocol::NONCE_LEN];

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

/// The pre-shared key both ends derive. Its `Debug` output hides the bytes, so it can't leak
/// into a log by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct Psk([u8; 32]);

impl Psk {
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl fmt::Debug for Psk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Psk(..)")
    }
}

/// Which side a proof speaks for, so the host can't just echo the phone's proof back.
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
}

/// The key: HKDF-SHA256 with the code's six ASCII digits as input, `client || server` nonces as
/// salt, and [`INFO`].
pub fn derive_psk(code: PairingCode, client: &Nonce, server: &Nonce) -> Psk {
    let salt = [client.as_slice(), server.as_slice()].concat();
    let hk = Hkdf::<Sha256>::new(Some(&salt), code.digits().as_bytes());
    let mut okm = [0u8; 32];
    hk.expand(INFO, &mut okm).expect("32 bytes is a valid HKDF-SHA256 output length");
    Psk(okm)
}

type HmacSha256 = Hmac<Sha256>;

fn mac(psk: &Psk, role: Role, client: &Nonce, server: &Nonce) -> HmacSha256 {
    let mut m = HmacSha256::new_from_slice(psk.as_bytes()).expect("HMAC takes a key of any length");
    m.update(role.label());
    m.update(client);
    m.update(server);
    m
}

/// A proof that `role` knows the key: HMAC-SHA256(psk, role || client || server).
pub fn proof(psk: &Psk, role: Role, client: &Nonce, server: &Nonce) -> [u8; 32] {
    mac(psk, role, client, server).finalize().into_bytes().into()
}

/// Checks a proof in constant time (no timing hints about how much of it was right).
pub fn verify(candidate: &[u8], psk: &Psk, role: Role, client: &Nonce, server: &Nonce) -> bool {
    mac(psk, role, client, server).verify_slice(candidate).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: Nonce = [0x01; 16];
    const S: Nonce = [0x02; 16];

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
    fn the_right_code_verifies_and_a_wrong_one_does_not() {
        // Ported from Duo Keys.
        let phone = derive_psk(PairingCode::parse("123456").unwrap(), &C, &S);
        let p = proof(&phone, Role::Phone, &C, &S);
        assert!(verify(&p, &derive_psk(PairingCode::parse("123456").unwrap(), &C, &S), Role::Phone, &C, &S));
        assert!(!verify(&p, &derive_psk(PairingCode::parse("123457").unwrap(), &C, &S), Role::Phone, &C, &S));
        // A phone proof doesn't pass as the host's.
        assert!(!verify(&p, &phone, Role::Host, &C, &S));
        // Swapped nonces give a different key.
        assert_ne!(derive_psk(PairingCode::parse("123456").unwrap(), &S, &C), phone);
    }

    #[test]
    fn psk_debug_hides_the_key() {
        let k = derive_psk(PairingCode::parse("000000").unwrap(), &C, &S);
        assert_eq!(format!("{k:?}"), "Psk(..)");
    }
}
