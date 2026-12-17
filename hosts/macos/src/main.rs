//! # myboard-mac: the Mac side of myBoard
//!
//! Run it in Terminal, or as the menu-bar app (`shells/macos`, which runs this program). It
//! waits on your local network for your phone, pairs the first time (scan the QR code, or type
//! the 6-digit code), then types and points for the phone.
//!
//! ```text
//! cargo run -p myboard-mac            start (shows a pairing code if no phone is paired yet)
//! cargo run -p myboard-mac -- pair    start and show a code to pair another phone
//! cargo run -p myboard-mac -- forget  forget every paired phone
//! myboard-mac --app                   for the menu-bar app: JSON lines out, commands in
//! ```
//!
//! How it's built (pure core, thin shell):
//!
//! | file          | what it does                                                       |
//! |---------------|--------------------------------------------------------------------|
//! | `main.rs`     | this file: the network loop. Bytes in, `session` decides, act      |
//! | `plan.rs`     | pure: an event from the phone -> what to post on the Mac            |
//! | `notes.rs`    | pure: what to tell the person, as text or JSON (never anything typed)|
//! | `store.rs`    | the paired phones' keys on disk (and nothing else)                 |
//! | `mac.rs`      | macOS calls: CGEvent posting, the Accessibility check, Bonjour     |
//! | `elsewhere.rs`| stand-ins for `mac.rs` so it builds and tests on other systems     |
//!
//! Every protocol and privacy rule lives in `myboard-core` (`session`, `privacy`): this program
//! never sees a key press that wasn't sealed by a paired phone.

mod notes;
mod plan;
mod store;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(target_os = "macos"))]
#[path = "elsewhere.rs"]
mod mac;

use myboard_core::pairing::{self, PairedKey, PairingCode};
use myboard_core::pairlink::{self, PairLink};
use myboard_core::privacy;
use myboard_core::session::{HostOutput, HostSession};
use notes::{Command, Note};
use std::io::{BufRead, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The Bonjour service the phone looks for.
pub const SERVICE_TYPE: &str = "_myboard._tcp";
/// The port we try first, so "connect by address" stays the same between runs.
const PORT: u16 = 47800;
/// The phone pings every second; this long with nothing means it's gone.
const SILENCE: Duration = Duration::from_secs(10);

/// What every connection shares: the paired keys and the pairing code on screen.
struct Shared {
    keys: Vec<PairedKey>,
    code: Option<PairingCode>,
    /// Wrong codes so far (five replace the code).
    failures: u32,
    /// What goes in the QR code besides the code: this Mac's name and addresses.
    name: String,
    addresses: Vec<String>,
    /// Talking to the menu-bar app (JSON lines) rather than a person in Terminal.
    app: bool,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let app = args.iter().any(|a| a == "--app");
    let rest: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--app").collect();
    match rest.as_slice() {
        [] => run(false, app),
        ["pair"] => run(true, app),
        ["forget"] => match store::forget() {
            Ok(()) => println!("Forgot every paired phone. Run myboard-mac again to pair."),
            Err(e) => eprintln!("Couldn't forget the paired phones: {e}"),
        },
        _ => println!("Usage: myboard-mac [pair | forget] [--app]"),
    }
}

/// Prints a note: as text, or as a JSON line for the menu-bar app.
fn say(app: bool, note: &Note) {
    println!("{}", if app { notes::json(note) } else { notes::text(note) });
    let _ = std::io::stdout().flush();
}

/// Starts the host: checks permission, listens, announces itself, serves each phone.
fn run(pair_now: bool, app: bool) {
    let listener = match listen() {
        Ok(l) => l,
        Err(e) => return say(app, &Note::Problem(format!("Couldn't open a network port: {e}"))),
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(PORT);
    let name = mac::computer_name();
    let addresses = phone_addresses(&own_addresses(), port);
    let keys = store::load();
    let code = (pair_now || keys.is_empty()).then(new_code);
    let shared = Arc::new(Mutex::new(Shared { keys, code, failures: 0, name: name.clone(), addresses, app }));

    if !app {
        println!("myBoard for Mac");
    }
    if !mac::can_type() {
        mac::ask_to_type();
    }
    say(app, &Note::CanType(mac::can_type()));
    if mac::advertise(&name, port).is_err() {
        say(app, &Note::NoBonjour);
    }
    shared.lock().unwrap().addresses.iter().for_each(|a| say(app, &Note::Address(a.clone())));
    show_code(&shared.lock().unwrap());

    if app {
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || listen_to_app(&shared));
        std::thread::spawn(watch_access);
    }
    for stream in listener.incoming().flatten() {
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || serve(stream, &shared));
    }
}

/// Shows the pairing code, if there is one: the code and its link, and in Terminal the QR
/// code itself (the menu-bar app draws its own).
fn show_code(s: &Shared) {
    let Some(code) = s.code else { return };
    let link = pairlink::link(&PairLink { code, name: s.name.clone(), addresses: s.addresses.clone() });
    if !s.app
        && let Ok(qr) = qrcode::QrCode::new(&link)
    {
        use qrcode::render::unicode::Dense1x2;
        // Light on dark, as terminals usually are.
        println!("{}", qr.render::<Dense1x2>().dark_color(Dense1x2::Light).light_color(Dense1x2::Dark).build());
    }
    say(s.app, &Note::Code { code: code.digits(), link });
}

/// The addresses a phone can reach us at, for the QR code and the address hint: home and
/// office network addresses only (192.168.x.x, 10.x.x.x, 172.16-31.x.x). Not loopback, not
/// self-assigned 169.254.x.x (no use over Wi-Fi), not VPN or CGNAT ranges such as 100.x.x.x
/// (the phone refuses those anyway).
fn phone_addresses(own: &[IpAddr], port: u16) -> Vec<String> {
    own.iter()
        .filter_map(|a| match a {
            IpAddr::V4(v4) if v4.is_private() => Some(format!("{v4}:{port}")),
            _ => None,
        })
        .collect()
}

/// Tells the menu-bar app when the Accessibility permission changes, so it doesn't keep saying
/// "can't type" after you allow it.
fn watch_access() {
    let mut last = mac::can_type();
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let now = mac::can_type();
        if now != last {
            last = now;
            say(true, &Note::CanType(now));
        }
    }
}

/// Commands from the menu-bar app, one per line, until it closes our input.
fn listen_to_app(shared: &Mutex<Shared>) {
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let mut s = shared.lock().unwrap();
        match notes::command(&line) {
            Some(Command::Pair) => {
                s.code = Some(new_code());
                s.failures = 0;
                show_code(&s);
            }
            Some(Command::StopPairing) => s.code = None,
            Some(Command::Forget) => match store::forget() {
                Ok(()) => {
                    s.keys.clear();
                    say(true, &Note::Forgot);
                }
                Err(e) => say(true, &Note::Problem(format!("Couldn't forget the paired phones: {e}"))),
            },
            None => {}
        }
    }
    // The app went away: so do we.
    std::process::exit(0);
}

/// Listens on all addresses (IPv6 and IPv4), on `PORT` if it's free.
fn listen() -> std::io::Result<TcpListener> {
    ["[::]", "0.0.0.0"]
        .iter()
        .flat_map(|host| [format!("{host}:{PORT}"), format!("{host}:0")])
        .map(TcpListener::bind)
        .find(Result::is_ok)
        .unwrap_or_else(|| TcpListener::bind(("0.0.0.0", 0)))
}

/// This computer's own addresses (for the local-network check and the address hint).
fn own_addresses() -> Vec<IpAddr> {
    if_addrs::get_if_addrs().map(|all| all.into_iter().map(|i| i.ip()).collect()).unwrap_or_default()
}

/// A fresh, evenly random pairing code.
fn new_code() -> PairingCode {
    std::iter::repeat_with(|| getrandom::u32().expect("the OS has a random number generator"))
        .find_map(PairingCode::from_random)
        .expect("a code comes up within a few draws")
}

/// One phone's connection, from first byte to hang-up.
fn serve(mut stream: TcpStream, shared: &Mutex<Shared>) {
    // Only ever talk to the local network.
    let prefixes: Vec<_> = own_addresses().iter().filter_map(|a| privacy::prefix64(&a.to_string())).collect();
    let local = stream.peer_addr().is_ok_and(|a| privacy::is_local(&a.ip().to_string(), &prefixes));
    if !local {
        return eprintln!("Refused a connection from outside the local network.");
    }
    let app = shared.lock().unwrap().app;
    let _ = stream.set_nodelay(true); // send each frame at once
    let _ = stream.set_read_timeout(Some(SILENCE));

    let mut entropy = [0u8; pairing::ENTROPY_LEN];
    if getrandom::fill(&mut entropy).is_err() {
        return eprintln!("No random numbers available; can't pair safely.");
    }
    let (keys, code) = {
        let s = shared.lock().unwrap();
        (s.keys.clone(), s.code)
    };

    let started = Instant::now();
    let mut session = HostSession::new(keys, code, entropy);
    let mut held = plan::Held::default();
    let mut warned = false;
    let mut buf = [0u8; 4096];

    while let Ok(n @ 1..) = stream.read(&mut buf) {
        let (next, outputs) = session.receive(&buf[..n]);
        session = next;
        for output in outputs {
            match output {
                HostOutput::Write(bytes) => {
                    if stream.write_all(&bytes).is_err() {
                        return;
                    }
                }
                HostOutput::Paired(key) => paired(shared, key),
                HostOutput::WrongCode => wrong_code(shared),
                HostOutput::Opened(_) => {}
                HostOutput::Named(name) => say(app, &Note::Connected(name)),
                HostOutput::Input(event) => {
                    // Checked every time, so granting access mid-session just works.
                    if mac::can_type() {
                        let now = started.elapsed().as_secs_f64();
                        let (next, posts) = plan::plan(&event, &held, mac::pointer(), mac::screens(), now);
                        held = next;
                        posts.into_iter().for_each(mac::post);
                    } else if !warned {
                        warned = true;
                        say(app, &Note::NeedsAccess);
                    }
                }
                HostOutput::Ended(why) => say(app, &Note::Disconnected(why.to_string())),
            }
        }
        if session.ended().is_some() {
            return;
        }
    }
    if session.is_open() {
        say(app, &Note::Disconnected("The connection closed.".into()));
    }
}

/// A new phone paired: keep its key, retire the code.
fn paired(shared: &Mutex<Shared>, key: PairedKey) {
    let mut s = shared.lock().unwrap();
    s.keys.push(key);
    s.code = None;
    s.failures = 0;
    match store::save(&s.keys) {
        Ok(()) => say(s.app, &Note::Paired),
        Err(e) => say(s.app, &Note::Problem(format!("Paired, but couldn't save the key ({e}): pair again next time."))),
    }
}

/// A wrong code: count it, and show a new code after five.
fn wrong_code(shared: &Mutex<Shared>) {
    let mut s = shared.lock().unwrap();
    let (failures, replace) = pairing::after_wrong_code(s.failures);
    s.failures = failures;
    if replace {
        s.code = Some(new_code());
        say(s.app, &Note::TooManyTries);
        show_code(&s);
    } else {
        say(s.app, &Note::WrongCode { tries: failures, max: pairing::MAX_TRIES });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_qr_code_offers_only_home_network_addresses() {
        let own: Vec<IpAddr> = ["127.0.0.1", "169.254.10.2", "192.168.1.20", "100.101.102.103", "10.0.0.5", "fe80::1"]
            .iter()
            .map(|a| a.parse().unwrap())
            .collect();
        assert_eq!(phone_addresses(&own, 47800), ["192.168.1.20:47800", "10.0.0.5:47800"]);
    }
}
