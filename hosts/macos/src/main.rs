//! # myboard-mac: the Mac side of myBoard
//!
//! Run it in Terminal. It waits on your local network for your phone, pairs with a 6-digit
//! code the first time, then types and points for the phone.
//!
//! ```text
//! cargo run -p myboard-mac            start (shows a pairing code if no phone is paired yet)
//! cargo run -p myboard-mac -- pair    start and show a code to pair another phone
//! cargo run -p myboard-mac -- forget  forget every paired phone
//! ```
//!
//! How it's built (pure core, thin shell):
//!
//! | file          | what it does                                                       |
//! |---------------|--------------------------------------------------------------------|
//! | `main.rs`     | this file: the network loop. Bytes in, `session` decides, act      |
//! | `plan.rs`     | pure: an event from the phone -> what to post on the Mac            |
//! | `store.rs`    | the paired phones' keys on disk (and nothing else)                 |
//! | `mac.rs`      | macOS calls: CGEvent posting, the Accessibility check, Bonjour     |
//! | `elsewhere.rs`| stand-ins for `mac.rs` so it builds and tests on other systems     |
//!
//! Every protocol and privacy rule lives in `myboard-core` (`session`, `privacy`): this program
//! never sees a key press that wasn't sealed by a paired phone.

mod plan;
mod store;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(not(target_os = "macos"))]
#[path = "elsewhere.rs"]
mod mac;

use myboard_core::pairing::{self, PairedKey, PairingCode};
use myboard_core::privacy;
use myboard_core::session::{HostOutput, HostSession};
use std::io::{Read, Write};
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
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        None => run(false),
        Some("pair") => run(true),
        Some("forget") => match store::forget() {
            Ok(()) => println!("Forgot every paired phone. Run myboard-mac again to pair."),
            Err(e) => eprintln!("Couldn't forget the paired phones: {e}"),
        },
        Some(_) => println!("Usage: myboard-mac [pair | forget]"),
    }
}

/// Starts the host: checks permission, listens, announces itself, serves each phone.
fn run(pair_now: bool) {
    let keys = store::load();
    let code = (pair_now || keys.is_empty()).then(new_code);
    let shared = Arc::new(Mutex::new(Shared { keys, code, failures: 0 }));

    println!("myBoard for Mac");
    report_permission();

    let listener = match listen() {
        Ok(l) => l,
        Err(e) => return eprintln!("Couldn't open a network port: {e}"),
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(PORT);
    match mac::advertise(port) {
        Ok(()) => println!("Your phone will find this computer on the local network."),
        Err(_) => println!("Bonjour isn't available; connect by address."),
    }
    for address in own_addresses().iter().filter(|a| a.is_ipv4() && !a.is_loopback()) {
        println!("Or connect by address: {address}:{port}");
    }
    if let Some(code) = shared.lock().unwrap().code {
        println!("\nPairing code: {code}  (type it on your phone)\n");
    }

    for stream in listener.incoming().flatten() {
        let shared = Arc::clone(&shared);
        std::thread::spawn(move || serve(stream, &shared));
    }
}

/// Says whether this Mac lets us type, and how to fix it if not.
fn report_permission() {
    if mac::can_type() {
        println!("Can type: yes");
    } else {
        mac::ask_to_type();
        println!("Can type: no");
        println!("  Allow it in System Settings > Privacy & Security > Accessibility (for the app");
        println!("  you run this from, such as Terminal). It's checked on every key: no restart needed.");
    }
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
                HostOutput::Opened(_) => println!("A paired phone connected."),
                HostOutput::Named(name) => println!("Connected to {name}."),
                HostOutput::Input(event) => {
                    // Checked every time, so granting access mid-session just works.
                    if mac::can_type() {
                        let now = started.elapsed().as_secs_f64();
                        let (next, posts) = plan::plan(&event, &held, mac::pointer(), mac::screens(), now);
                        held = next;
                        posts.into_iter().for_each(mac::post);
                    } else if !warned {
                        warned = true;
                        println!("The phone is typing, but this Mac doesn't allow it yet (see Accessibility above).");
                    }
                }
                HostOutput::Ended(why) => println!("Disconnected: {why}"),
            }
        }
        if session.ended().is_some() {
            return;
        }
    }
    if session.is_open() {
        println!("Disconnected.");
    }
}

/// A new phone paired: keep its key, retire the code.
fn paired(shared: &Mutex<Shared>, key: PairedKey) {
    let mut s = shared.lock().unwrap();
    s.keys.push(key);
    s.code = None;
    s.failures = 0;
    match store::save(&s.keys) {
        Ok(()) => println!("Paired. This phone will connect without a code from now on."),
        Err(e) => eprintln!("Paired, but couldn't save the key ({e}): you'll pair again next time."),
    }
}

/// A wrong code: count it, and show a new code after five.
fn wrong_code(shared: &Mutex<Shared>) {
    let mut s = shared.lock().unwrap();
    let (failures, replace) = pairing::after_wrong_code(s.failures);
    s.failures = failures;
    if replace {
        let code = new_code();
        s.code = Some(code);
        println!("Too many wrong codes. New pairing code: {code}");
    } else {
        println!("A phone typed the wrong code ({failures} of {} tries).", pairing::MAX_TRIES);
    }
}
