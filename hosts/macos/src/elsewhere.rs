//! Stand-ins for `mac.rs` on other systems, so the host builds and its tests run anywhere
//! (handy for trying the protocol from a Linux box). Nothing is ever posted.

use crate::plan::{Bounds, Post};

pub fn can_type() -> bool {
    false
}

pub fn ask_to_type() -> bool {
    false
}

pub fn pointer() -> (f64, f64) {
    (0.0, 0.0)
}

pub fn screens() -> Bounds {
    Bounds { x: 0.0, y: 0.0, width: 1440.0, height: 900.0 }
}

pub fn post(_: Post) {}

/// No Bonjour here: phones connect by address.
pub fn advertise(_name: &str, _port: u16) -> Result<(), i32> {
    Err(-1)
}

/// This computer's name, from the usual environment variables.
pub fn computer_name() -> String {
    std::env::var("HOSTNAME").or_else(|_| std::env::var("HOST")).unwrap_or_else(|_| "This computer".into())
}
