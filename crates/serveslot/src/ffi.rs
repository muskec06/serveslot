//! C ABI draft for embedding from other languages (`include/serveslot.h`).
//!
//! Handles are opaque pointers owned by the caller until the matching
//! `*_close` / `serveslot_stop`. Functions return 0 (or a length) on success
//! and -1 on error; no error strings yet (draft).
#![allow(unsafe_code)] // FFI boundary: raw pointers from C, checked for null.

use std::ffi::{c_char, c_int, CStr};
use std::time::Duration;

use crate::{Event, Host, Publisher, Subscriber};

/// Event kinds of `serveslot_next_event`.
pub const SERVESLOT_STARTED: c_int = 1;
pub const SERVESLOT_EXITED: c_int = 2;
pub const SERVESLOT_FAILED: c_int = 3;
pub const SERVESLOT_DONE: c_int = 4;

/// # Safety
/// `p` is null or a NUL-terminated string valid for this call.
unsafe fn str_arg<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    // SAFETY: non-null and NUL-terminated per the C contract above.
    unsafe { CStr::from_ptr(p) }.to_str().ok()
}

/// Starts the plugins under `slots_dir`; state under `state_dir` (may be
/// NULL: a temp folder). Returns NULL on error.
///
/// # Safety
/// String arguments are NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn serveslot_start(
    slots_dir: *const c_char,
    state_dir: *const c_char,
) -> *mut Host {
    // SAFETY: forwarded C contract.
    let Some(slots) = (unsafe { str_arg(slots_dir) }) else {
        return std::ptr::null_mut();
    };
    let mut b = Host::builder(slots);
    // SAFETY: forwarded C contract.
    if let Some(s) = unsafe { str_arg(state_dir) } {
        b = b.state_dir(s);
    }
    match b.start() {
        Ok(h) => Box::into_raw(Box::new(h)),
        Err(_) => std::ptr::null_mut(),
    }
}

/// Stops every plugin and frees the host.
///
/// # Safety
/// `host` is NULL or came from `serveslot_start` and is not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn serveslot_stop(host: *mut Host) {
    if !host.is_null() {
        // SAFETY: ownership returns from C exactly once.
        drop(unsafe { Box::from_raw(host) });
    }
}

/// Opens the application's publisher of `topic`; NULL on error.
///
/// # Safety
/// `host` is a live handle; `topic` is NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publisher_open(
    host: *const Host,
    topic: *const c_char,
) -> *mut Publisher {
    // SAFETY: caller passes a live handle and a C string.
    let (Some(h), Some(t)) = (unsafe { host.as_ref() }, unsafe { str_arg(topic) }) else {
        return std::ptr::null_mut();
    };
    h.publisher(t)
        .map_or(std::ptr::null_mut(), |p| Box::into_raw(Box::new(p)))
}

/// Publishes `len` bytes; 0 or -1.
///
/// # Safety
/// `p` is a live publisher; `data` points to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publish(
    p: *mut Publisher,
    data: *const u8,
    len: usize,
) -> c_int {
    // SAFETY: live handle from serveslot_publisher_open.
    let Some(p) = (unsafe { p.as_mut() }) else {
        return -1;
    };
    if data.is_null() {
        return -1;
    }
    // SAFETY: `data` is valid for `len` bytes per the contract.
    let buf = unsafe { std::slice::from_raw_parts(data, len) };
    p.send(buf).map_or(-1, |_| 0)
}

/// # Safety
/// `p` is NULL or a publisher not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publisher_close(p: *mut Publisher) {
    if !p.is_null() {
        // SAFETY: ownership returns from C exactly once.
        drop(unsafe { Box::from_raw(p) });
    }
}

/// Opens a subscriber of `topic`; NULL on error.
///
/// # Safety
/// `host` is a live handle; `topic` is NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn serveslot_subscriber_open(
    host: *const Host,
    topic: *const c_char,
) -> *mut Subscriber {
    // SAFETY: caller passes a live handle and a C string.
    let (Some(h), Some(t)) = (unsafe { host.as_ref() }, unsafe { str_arg(topic) }) else {
        return std::ptr::null_mut();
    };
    h.subscriber(t)
        .map_or(std::ptr::null_mut(), |s| Box::into_raw(Box::new(s)))
}

/// Copies the next record into `buf` (at most `cap` bytes). Returns its
/// length, 0 after `timeout_ms` without a record, -1 on error.
///
/// # Safety
/// `s` is a live subscriber; `buf` points to `cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn serveslot_recv(
    s: *mut Subscriber,
    buf: *mut u8,
    cap: usize,
    timeout_ms: u32,
) -> isize {
    // SAFETY: live handle from serveslot_subscriber_open.
    let Some(s) = (unsafe { s.as_mut() }) else {
        return -1;
    };
    if buf.is_null() {
        return -1;
    }
    // SAFETY: `buf` is valid for `cap` bytes per the contract.
    let out = unsafe { std::slice::from_raw_parts_mut(buf, cap) };
    match s.recv_timeout(out, Duration::from_millis(u64::from(timeout_ms))) {
        Some(n) => n as isize,
        None => 0,
    }
}

/// # Safety
/// `s` is NULL or a subscriber not used afterwards.
#[no_mangle]
pub unsafe extern "C" fn serveslot_subscriber_close(s: *mut Subscriber) {
    if !s.is_null() {
        // SAFETY: ownership returns from C exactly once.
        drop(unsafe { Box::from_raw(s) });
    }
}

/// Takes the next plugin event without waiting. Returns 1 and fills
/// `kind` (SERVESLOT_*), `restarts` and the NUL-terminated plugin name
/// (truncated to `name_cap`), or 0 when there is none.
///
/// # Safety
/// `host` is live; `name` points to `name_cap` bytes; `kind`, `restarts`
/// are writable.
#[no_mangle]
pub unsafe extern "C" fn serveslot_next_event(
    host: *const Host,
    name: *mut c_char,
    name_cap: usize,
    kind: *mut c_int,
    restarts: *mut c_int,
) -> c_int {
    // SAFETY: live handle.
    let Some(h) = (unsafe { host.as_ref() }) else {
        return -1;
    };
    if name.is_null() || name_cap == 0 || kind.is_null() || restarts.is_null() {
        return -1;
    }
    let Ok(ev) = h.events().try_recv() else {
        return 0;
    };
    let (k, n, r) = match &ev {
        Event::Started { name, restarts, .. } => (SERVESLOT_STARTED, name, *restarts),
        Event::Exited { name, restarts, .. } => (SERVESLOT_EXITED, name, *restarts),
        Event::Failed { name, .. } => (SERVESLOT_FAILED, name, 0),
        Event::Done { name } => (SERVESLOT_DONE, name, 0),
    };
    let bytes = n.as_bytes();
    let len = bytes.len().min(name_cap - 1);
    // SAFETY: `name` has `name_cap` bytes; we write `len + 1 <= name_cap`.
    unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), name.cast::<u8>(), len);
        *name.add(len) = 0;
        *kind = k;
        *restarts = r as c_int;
    }
    1
}
