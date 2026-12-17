//! Pairing links: what the computer's QR code holds, so the phone can pair by scanning instead
//! of typing.
//!
//! ```text
//! myboard://pair?code=042917&name=Sean%27s%20MacBook&at=192.168.1.20:47800
//! ```
//!
//! - `code`: the same 6-digit code the computer shows. It's no more secret in a QR code than on
//!   the screen: anyone who can see the screen can read either. Pairing still runs SPAKE2
//!   (`pairing.rs`), so the code never crosses the network.
//! - `name`: the computer's name on Bonjour, so the phone picks the right one and remembers
//!   it under the name it will find it by next time.
//! - `at` (optional, repeatable): addresses to try when Bonjour is blocked. Only addresses on
//!   the local network are kept ([`crate::privacy::is_local`]); any others are dropped, never
//!   dialled.
//!
//! Pure: [`link`] writes one, [`parse`] reads one and refuses anything malformed.

use crate::pairing::PairingCode;
use crate::privacy;

/// The start of every pairing link.
pub const PREFIX: &str = "myboard://pair?";
/// The longest link [`parse`] reads (a QR code that size is still easy to scan).
pub const MAX_LEN: usize = 512;

/// What a pairing link says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairLink {
    pub code: PairingCode,
    /// The computer's Bonjour name.
    pub name: String,
    /// "host:port" addresses to try if the name isn't found, all on the local network.
    pub addresses: Vec<String>,
}

/// The link for a QR code.
pub fn link(p: &PairLink) -> String {
    let at = p.addresses.iter().map(|a| format!("&at={}", escape(a)));
    format!("{PREFIX}code={}&name={}{}", p.code.digits(), escape(&p.name), at.collect::<String>())
}

/// Reads a scanned link. `None` for anything that isn't a whole, valid pairing link.
pub fn parse(s: &str) -> Option<PairLink> {
    let query = s.strip_prefix(PREFIX).filter(|_| s.len() <= MAX_LEN)?;
    let pairs: Vec<(&str, String)> = query
        .split('&')
        .map(|kv| kv.split_once('=').and_then(|(k, v)| Some((k, unescape(v)?))))
        .collect::<Option<_>>()?;
    let one = |key: &str| {
        let mut found = pairs.iter().filter(|(k, _)| *k == key);
        match (found.next(), found.next()) {
            (Some((_, v)), None) => Some(v.clone()),
            _ => None, // missing, or given twice
        }
    };
    let code = PairingCode::parse(&one("code")?)?;
    let name = one("name").filter(|n| !n.is_empty() && n.len() <= 64)?;
    let addresses = pairs.iter().filter(|(k, _)| *k == "at").map(|(_, v)| v.clone());
    let addresses = addresses.filter(|a| is_local_address(a)).collect();
    Some(PairLink { code, name, addresses })
}

/// "host:port" (or "[v6]:port") with a local host and a real port.
fn is_local_address(a: &str) -> bool {
    let Some((host, port)) = a.rsplit_once(':') else { return false };
    let host = host.trim_start_matches('[').trim_end_matches(']');
    port.parse::<u16>().is_ok_and(|p| p != 0) && privacy::is_local(host, &[])
}

/// Percent-encodes everything but letters, digits and `-._~:[]`.
fn escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b':' | b'[' | b']' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Undoes [`escape`]. `None` for a broken `%` sequence or bytes that aren't UTF-8.
fn unescape(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PairLink {
        PairLink {
            code: PairingCode::parse("042917").unwrap(),
            name: "Sean's MacBook Air".into(),
            addresses: vec!["192.168.1.20:47800".into(), "[fe80::1]:47800".into()],
        }
    }

    #[test]
    fn a_link_reads_back_as_written() {
        let s = link(&sample());
        assert!(s.starts_with("myboard://pair?code=042917&name=Sean%27s%20MacBook%20Air&at=192.168.1.20:47800"));
        assert_eq!(parse(&s), Some(sample()));
    }

    #[test]
    fn addresses_are_optional() {
        let p = parse("myboard://pair?code=123456&name=Mac").unwrap();
        assert!(p.addresses.is_empty());
    }

    #[test]
    fn broken_links_are_refused() {
        let bad = [
            "https://example.com/?code=123456&name=Mac",       // not ours
            "myboard://pair?code=12345&name=Mac",              // five digits
            "myboard://pair?code=123456",                      // no name
            "myboard://pair?code=123456&code=654321&name=Mac", // two codes
            "myboard://pair?code=123456&name=M%2",             // broken escape
        ];
        for s in bad {
            assert_eq!(parse(s), None, "{s}");
        }
        let outside = parse("myboard://pair?code=123456&name=Mac&at=8.8.8.8:47800&at=192.168.1.20").unwrap();
        assert!(outside.addresses.is_empty(), "not local, and no port: both dropped, never dialled");
        assert_eq!(parse(&format!("myboard://pair?code=123456&name={}", "a".repeat(600))), None, "too long");
    }
}
