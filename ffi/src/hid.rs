//! `HidKeyboard`: the phone as an ordinary Bluetooth keyboard and mouse, as the app sees it.
//! Wraps `hid::Hid`.
//!
//! The app owns the Bluetooth service. It hands every event to `push`, then sends what `next`
//! says until there's nothing left, saying `sent` or `busy` after each. All the meaning (which
//! bytes, in what order, how fast) is in the core.

use crate::Event;
use myboard_core::hid::{self, Computer, Hid, Step};
use std::sync::{Arc, Mutex};

/// The kind of computer in Bluetooth mode (a plain keyboard can't ask).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ComputerKind {
    /// A Mac or an iPad.
    Mac,
    Windows,
    Linux,
}

impl From<ComputerKind> for Computer {
    fn from(k: ComputerKind) -> Computer {
        match k {
            ComputerKind::Mac => Computer::Mac,
            ComputerKind::Windows => Computer::Windows,
            ComputerKind::Linux => Computer::Linux,
        }
    }
}

/// What to do next.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum HidStep {
    /// Send these bytes as this report, then call `sent` (or `busy` if Bluetooth refused).
    Send {
        report: u8,
        bytes: Vec<u8>,
    },
    /// Ask again in this many seconds.
    Wait {
        seconds: f64,
    },
    Nothing,
}

/// The report map: what each report's bytes mean, for the computer.
#[uniffi::export]
pub fn hid_report_map() -> Vec<u8> {
    hid::REPORT_MAP.to_vec()
}

/// The ids of the reports the phone sends: keyboard, mouse, media keys.
#[uniffi::export]
pub fn hid_report_ids() -> Vec<u8> {
    vec![hid::KEYBOARD, hid::MOUSE, hid::MEDIA]
}

/// The keyboard and mouse one computer sees. Make a new one for each connection.
#[derive(uniffi::Object)]
pub struct HidKeyboard {
    hid: Mutex<Hid>,
}

#[uniffi::export]
impl HidKeyboard {
    #[uniffi::constructor]
    pub fn new(computer: ComputerKind) -> Arc<HidKeyboard> {
        Arc::new(HidKeyboard { hid: Mutex::new(Hid::new(computer.into())) })
    }

    pub fn push(&self, event: Event) {
        if let Some(msg) = event.to_message() {
            self.change(|h| h.push(&msg));
        }
    }

    /// `now` is in seconds, on any clock that only goes forward.
    pub fn next(&self, now: f64) -> HidStep {
        match self.hid.lock().unwrap().next(now) {
            Step::Send(r) => HidStep::Send { report: r.id, bytes: r.bytes },
            Step::Wait(seconds) => HidStep::Wait { seconds },
            Step::Nothing => HidStep::Nothing,
        }
    }

    pub fn sent(&self, now: f64) {
        self.change(|h| h.sent(now));
    }

    pub fn busy(&self) {
        self.change(Hid::busy);
    }

    /// Let go of every key and button.
    pub fn release(&self) {
        self.change(Hid::release);
    }

    /// A report as it stands now, for when the computer asks.
    pub fn report(&self, id: u8) -> Vec<u8> {
        self.hid.lock().unwrap().report(id).bytes
    }
}

impl HidKeyboard {
    fn change(&self, f: impl FnOnce(Hid) -> Hid) {
        let mut slot = self.hid.lock().unwrap();
        *slot = f(slot.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_becomes_a_report_once() {
        let k = HidKeyboard::new(ComputerKind::Windows);
        k.push(Event::Key { usage: 4, mods: 2, down: true });
        let step = HidStep::Send { report: 1, bytes: vec![2, 0, 4, 0, 0, 0, 0, 0] };
        assert_eq!(k.next(0.0), step);
        assert_eq!(k.next(0.0), step, "asking doesn't send it");
        k.sent(0.0);
        assert_eq!(k.next(0.0), HidStep::Nothing);
        k.push(Event::Key { usage: 4, mods: 0x10, down: true }); // not a real modifier
        assert_eq!(k.next(0.0), HidStep::Nothing);
    }
}
