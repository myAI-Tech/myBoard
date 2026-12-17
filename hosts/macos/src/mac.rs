//! The Mac-only shell: posting events with CGEvent, the Accessibility permission, and
//! advertising on Bonjour. Everything here is a thin call into macOS; the decisions are in
//! `plan.rs`.
//!
//! **Privacy:** this file only *posts* events. It has no event taps, reads no keyboard,
//! clipboard or screen, and needs no Input Monitoring permission (see `docs/PRIVACY.md`).

use crate::plan::{Bounds, Post};
use core_graphics::display::CGDisplay;
use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, CGEventType, CGMouseButton, EventField};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::CGPoint;
use myboard_core::protocol::MouseButton;
use std::ffi::{CString, c_char, c_void};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
}

/// Whether macOS lets this app post key and mouse events (Privacy & Security > Accessibility).
/// Checked before every event: granting access while it runs works without a restart.
pub fn can_type() -> bool {
    unsafe { CGPreflightPostEventAccess() }
}

/// Asks macOS to show its Accessibility request (it only shows it once; after that, only
/// System Settings can change it).
pub fn ask_to_type() -> bool {
    unsafe { CGRequestPostEventAccess() }
}

/// Where the pointer is now.
pub fn pointer() -> (f64, f64) {
    let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState).ok();
    source.and_then(|s| CGEvent::new(s).ok()).map_or((0.0, 0.0), |e| {
        let p = e.location();
        (p.x, p.y)
    })
}

/// The box round every screen, so the pointer can reach all of them.
pub fn screens() -> Bounds {
    let ids = CGDisplay::active_displays().unwrap_or_default();
    let rects: Vec<_> = ids.into_iter().map(|id| CGDisplay::new(id).bounds()).collect();
    let main = CGDisplay::main().bounds();
    let (x0, y0, x1, y1) = rects.iter().fold(
        (main.origin.x, main.origin.y, main.origin.x + main.size.width, main.origin.y + main.size.height),
        |(x0, y0, x1, y1), r| {
            (
                x0.min(r.origin.x),
                y0.min(r.origin.y),
                x1.max(r.origin.x + r.size.width),
                y1.max(r.origin.y + r.size.height),
            )
        },
    );
    Bounds { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }
}

/// Posts one planned event.
pub fn post(p: Post) {
    let Ok(source) = CGEventSource::new(CGEventSourceStateID::HIDSystemState) else { return };
    let event = match p {
        Post::Key { code, down, flags } => CGEvent::new_keyboard_event(source, code, down).ok().inspect(|e| {
            e.set_flags(CGEventFlags::from_bits_truncate(flags));
        }),
        Post::Move { x, y, drag } => {
            let kind = match drag {
                Some(MouseButton::Left) => CGEventType::LeftMouseDragged,
                Some(MouseButton::Right) => CGEventType::RightMouseDragged,
                Some(MouseButton::Middle) => CGEventType::OtherMouseDragged,
                None => CGEventType::MouseMoved,
            };
            CGEvent::new_mouse_event(source, kind, CGPoint::new(x, y), button(drag.unwrap_or(MouseButton::Left))).ok()
        }
        Post::Click { button: b, down, x, y, count } => {
            let kind = match (b, down) {
                (MouseButton::Left, true) => CGEventType::LeftMouseDown,
                (MouseButton::Left, false) => CGEventType::LeftMouseUp,
                (MouseButton::Right, true) => CGEventType::RightMouseDown,
                (MouseButton::Right, false) => CGEventType::RightMouseUp,
                (MouseButton::Middle, true) => CGEventType::OtherMouseDown,
                (MouseButton::Middle, false) => CGEventType::OtherMouseUp,
            };
            CGEvent::new_mouse_event(source, kind, CGPoint::new(x, y), button(b)).ok().inspect(|e| {
                // The click count makes double clicks work (select a word, open a file).
                e.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, count);
            })
        }
        Post::Scroll { dy, dx } => {
            use core_graphics::event::ScrollEventUnit;
            CGEvent::new_scroll_event(source, ScrollEventUnit::PIXEL, 2, dy, dx, 0).ok()
        }
    };
    if let Some(e) = event {
        e.post(CGEventTapLocation::HID);
    }
}

fn button(b: MouseButton) -> CGMouseButton {
    match b {
        MouseButton::Left => CGMouseButton::Left,
        MouseButton::Right => CGMouseButton::Right,
        MouseButton::Middle => CGMouseButton::Center,
    }
}

// --- Bonjour ---------------------------------------------------------------------------------

/// `DNSServiceRef`: an opaque handle from macOS's DNS-SD library (part of libSystem).
type DnsServiceRef = *mut c_void;

unsafe extern "C" {
    /// Registers a service with the system's mDNS responder (`dns_sd.h`).
    fn DNSServiceRegister(
        sd_ref: *mut DnsServiceRef,
        flags: u32,
        interface_index: u32,
        name: *const c_char,
        regtype: *const c_char,
        domain: *const c_char,
        host: *const c_char,
        port_network_order: u16,
        txt_len: u16,
        txt_record: *const c_void,
        callback: *const c_void,
        context: *mut c_void,
    ) -> i32;
}

/// Announces `_myboard._tcp` on `port`, in the `local.` domain only, under `name` (this Mac's
/// name: the same name goes in the pairing QR code, so the phone finds it by that name).
/// The announcement lasts as long as this program runs.
pub fn advertise(name: &str, port: u16) -> Result<(), i32> {
    let regtype = CString::new(crate::SERVICE_TYPE).expect("no NUL in the service type");
    let domain = CString::new("local.").expect("no NUL");
    let name = CString::new(name.replace('\0', "")).expect("NULs removed");
    let mut handle: DnsServiceRef = std::ptr::null_mut();
    // A null callback is allowed.
    let err = unsafe {
        DNSServiceRegister(
            &mut handle,
            0,
            0,
            name.as_ptr(),
            regtype.as_ptr(),
            domain.as_ptr(),
            std::ptr::null(),
            port.to_be(),
            0,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
        )
    };
    if err == 0 { Ok(()) } else { Err(err) }
}

// --- This Mac's name -------------------------------------------------------------------------

#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    /// The name in System Settings > General > Sharing ("Sean's MacBook Air").
    fn SCDynamicStoreCopyComputerName(store: *const c_void, encoding: *mut u32)
    -> core_foundation::string::CFStringRef;
}

/// This Mac's name, as people see it (and as Bonjour announces it).
pub fn computer_name() -> String {
    use core_foundation::base::TCFType;
    let name = unsafe { SCDynamicStoreCopyComputerName(std::ptr::null(), std::ptr::null_mut()) };
    if name.is_null() {
        return "Mac".into();
    }
    // "Copy" in the name: we own it, and the wrapper releases it.
    unsafe { core_foundation::string::CFString::wrap_under_create_rule(name) }.to_string()
}
