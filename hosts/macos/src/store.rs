//! The paired phones' keys, kept on disk between runs. Nothing else is ever written.
//!
//! One file, readable only by you (permissions 0600, like an SSH key), with one key per line
//! as hex. It holds no names, addresses or anything you typed. `myboard-mac forget` deletes it.
//!
//! `parse` and `format` are pure; `load` and `save` are the thin file-system shell.

use myboard_core::pairing::PairedKey;
use std::path::PathBuf;

const HEADER: &str = "# myBoard: keys of the phones paired with this computer. Delete to forget them all.";

/// Where the file lives: `~/Library/Application Support/myBoard/paired-phones` on a Mac.
pub fn path() -> Option<PathBuf> {
    let home = PathBuf::from(std::env::var_os("HOME")?);
    let dir = if cfg!(target_os = "macos") {
        home.join("Library/Application Support/myBoard")
    } else {
        home.join(".config/myboard")
    };
    Some(dir.join("paired-phones"))
}

/// The keys in a file's text. Lines that aren't a 64-digit hex key are skipped.
pub fn parse(text: &str) -> Vec<PairedKey> {
    text.lines().filter_map(|line| from_hex(line.trim())).map(PairedKey::from_bytes).collect()
}

/// The file's text for these keys.
pub fn format(keys: &[PairedKey]) -> String {
    let lines = keys.iter().map(|k| k.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>());
    std::iter::once(HEADER.to_string()).chain(lines).collect::<Vec<_>>().join("\n") + "\n"
}

fn from_hex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let bytes: Option<Vec<u8>> = (0..32).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect();
    bytes?.try_into().ok()
}

/// Reads the kept keys (none if there's no file yet).
pub fn load() -> Vec<PairedKey> {
    path().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| parse(&t)).unwrap_or_default()
}

/// Writes the kept keys, readable only by you.
pub fn save(keys: &[PairedKey]) -> std::io::Result<()> {
    let path = path().ok_or_else(|| std::io::Error::other("no home folder"))?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_private(&path, format(keys).as_bytes())
}

/// Forgets every paired phone.
pub fn forget() -> std::io::Result<()> {
    match path() {
        Some(p) if p.exists() => std::fs::remove_file(p),
        _ => Ok(()),
    }
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(path)?;
    f.write_all(bytes)
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip_through_the_file_text() {
        let keys = vec![PairedKey::from_bytes([0xab; 32]), PairedKey::from_bytes([0x01; 32])];
        let text = format(&keys);
        assert!(text.starts_with('#'));
        assert_eq!(parse(&text), keys);
    }

    #[test]
    fn anything_else_in_the_file_is_ignored() {
        assert!(parse("hello\n1234\n").is_empty());
        assert_eq!(parse(&"zz".repeat(32)), vec![]);
    }
}
