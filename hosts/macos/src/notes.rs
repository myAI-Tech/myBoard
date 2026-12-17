//! What the host tells the person: as plain lines in Terminal, or as JSON lines for the
//! menu-bar app (`shells/macos`), which runs this program and reads its output.
//!
//! **Privacy:** a [`Note`] can only say how the host is doing: there is no variant that carries
//! a key, a pointer position or anything typed, so typing can't reach the menu-bar app or a
//! terminal log through here (docs/PRIVACY.md).
//!
//! Pure: [`text`] and [`json`] turn a note into a line; `main.rs` prints it.

/// One thing worth saying.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    /// Whether macOS lets this program type (Accessibility).
    CanType(bool),
    /// The phone can also connect by this address ("192.168.1.20:47800").
    Address(String),
    /// Bonjour isn't available: phones must connect by address.
    NoBonjour,
    /// A pairing code is showing, with the link for its QR code.
    Code { code: String, link: String },
    /// Too many wrong codes: a new one replaced it (a `Code` note follows).
    TooManyTries,
    /// A phone typed a wrong code (`tries` of `max`).
    WrongCode { tries: u32, max: u32 },
    /// A new phone paired; the code is gone.
    Paired,
    /// The paired phones were forgotten.
    Forgot,
    /// A phone connected, by its name.
    Connected(String),
    /// The phone left, and why.
    Disconnected(String),
    /// The phone is typing but macOS won't let us post it yet.
    NeedsAccess,
    /// Something went wrong that the person should know about.
    Problem(String),
}

/// The line for Terminal.
pub fn text(n: &Note) -> String {
    match n {
        Note::CanType(true) => "Can type: yes".into(),
        Note::CanType(false) => "Can type: no. Allow it in System Settings > Privacy & Security > \
                                 Accessibility (for the app you run this from, such as Terminal). \
                                 It's checked on every key: no restart needed."
            .into(),
        Note::Address(a) => format!("Or connect by address: {a}"),
        Note::NoBonjour => "Bonjour isn't available; connect by address.".into(),
        Note::Code { code, .. } => format!("\nPairing code: {code}  (type it on your phone, or scan the QR code)\n"),
        Note::TooManyTries => "Too many wrong codes, so here's a new one.".into(),
        Note::WrongCode { tries, max } => format!("A phone typed the wrong code ({tries} of {max} tries)."),
        Note::Paired => "Paired. This phone will connect without a code from now on.".into(),
        Note::Forgot => "Forgot every paired phone.".into(),
        Note::Connected(name) => format!("Connected to {name}."),
        Note::Disconnected(why) => format!("Disconnected: {why}"),
        Note::NeedsAccess => "The phone is typing, but this Mac doesn't allow it yet (see Accessibility).".into(),
        Note::Problem(p) => p.clone(),
    }
}

/// The line for the menu-bar app: one JSON object, `{"note": ..., ...}`.
pub fn json(n: &Note) -> String {
    let (kind, fields): (&str, Vec<(&str, String)>) = match n {
        Note::CanType(yes) => ("can_type", vec![("value", yes.to_string())]),
        Note::Address(a) => ("address", vec![("value", quote(a))]),
        Note::NoBonjour => ("no_bonjour", vec![]),
        Note::Code { code, link } => ("code", vec![("code", quote(code)), ("link", quote(link))]),
        Note::TooManyTries => ("too_many_tries", vec![]),
        Note::WrongCode { tries, max } => ("wrong_code", vec![("tries", tries.to_string()), ("max", max.to_string())]),
        Note::Paired => ("paired", vec![]),
        Note::Forgot => ("forgot", vec![]),
        Note::Connected(name) => ("connected", vec![("name", quote(name))]),
        Note::Disconnected(why) => ("disconnected", vec![("why", quote(why))]),
        Note::NeedsAccess => ("needs_access", vec![]),
        Note::Problem(p) => ("problem", vec![("text", quote(p))]),
    };
    let rest: String = fields.iter().map(|(k, v)| format!(",\"{k}\":{v}")).collect();
    format!("{{\"note\":\"{kind}\"{rest}}}")
}

/// A JSON string, escaped.
fn quote(s: &str) -> String {
    let body: String = s
        .chars()
        .map(|c| match c {
            '"' => "\\\"".into(),
            '\\' => "\\\\".into(),
            c if (c as u32) < 0x20 => format!("\\u{:04x}", c as u32),
            c => c.to_string(),
        })
        .collect();
    format!("\"{body}\"")
}

/// A command from the menu-bar app, one per line on standard input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Show a code (and QR code) to pair another phone.
    Pair,
    /// Stop showing the code.
    StopPairing,
    /// Forget every paired phone.
    Forget,
}

pub fn command(line: &str) -> Option<Command> {
    match line.trim() {
        "pair" => Some(Command::Pair),
        "stop-pairing" => Some(Command::StopPairing),
        "forget" => Some(Command::Forget),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_become_json_lines() {
        let code = Note::Code { code: "042917".into(), link: "myboard://pair?code=042917".into() };
        assert_eq!(json(&code), r#"{"note":"code","code":"042917","link":"myboard://pair?code=042917"}"#);
        assert_eq!(json(&Note::CanType(true)), r#"{"note":"can_type","value":true}"#);
        assert_eq!(
            json(&Note::Connected("Sean's \"phone\"\n".into())),
            r#"{"note":"connected","name":"Sean's \"phone\"\u000a"}"#
        );
    }

    #[test]
    fn commands_are_whole_words() {
        assert_eq!(command("pair\n"), Some(Command::Pair));
        assert_eq!(command("forget"), Some(Command::Forget));
        assert_eq!(command("pair now"), None);
    }
}
