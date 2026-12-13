//! C ABI for embedding from other languages (`include/serveslot.h`), ABI
//! version 1.
//!
//! Handles are opaque pointers owned by the caller until the matching
//! `*_close` / `serveslot_stop`. Functions return 0 (or a length) on success
//! and -1 (or NULL) on error; `serveslot_last_error` then describes the
//! error of the calling thread.
#![allow(unsafe_code)] // FFI boundary: raw pointers from C, checked for null.

use std::cell::RefCell;
use std::ffi::{c_char, c_int, CStr, CString};
use std::time::Duration;

use crate::{Event, Exit, Host, Publisher, Subscriber};

/// Raised on any incompatible change of the functions or `serveslot_event`.
pub const SERVESLOT_ABI_VERSION: u32 = 1;

/// Event kinds (`serveslot_event.kind`).
pub const SERVESLOT_STARTED: c_int = 1;
pub const SERVESLOT_EXITED: c_int = 2;
pub const SERVESLOT_FAILED: c_int = 3;
pub const SERVESLOT_DONE: c_int = 4;

/// Bytes of `serveslot_event.name` / `.reason`, NUL included.
pub const SERVESLOT_NAME_MAX: usize = 128;
pub const SERVESLOT_REASON_MAX: usize = 256;

/// One plugin event. Fields that do not apply to `kind` are 0 (`exit_code`
/// is -1 when the process did not exit with a code).
#[repr(C)]
#[allow(non_camel_case_types)]
pub struct serveslot_event {
    pub kind: c_int,
    /// Restarts so far (STARTED, EXITED).
    pub restarts: c_int,
    /// Process id (STARTED).
    pub pid: c_int,
    /// Exit code (EXITED with a code), else -1.
    pub exit_code: c_int,
    /// Signal that ended the process (EXITED), else 0.
    pub signal: c_int,
    /// 1 when the kernel killed it for its memory limit (EXITED).
    pub oom: c_int,
    pub name: [c_char; SERVESLOT_NAME_MAX],
    /// Why it was left stopped (FAILED), else empty.
    pub reason: [c_char; SERVESLOT_REASON_MAX],
}

thread_local! {
    static LAST_ERROR: RefCell<CString> = RefCell::new(CString::default());
}

fn set_error(msg: impl std::fmt::Display) {
    let s = msg.to_string().replace('\0', " ");
    LAST_ERROR.with(|e| *e.borrow_mut() = CString::new(s).unwrap_or_default());
}

/// Message of the calling thread's last error ("" if none). Valid until the
/// next Serveslot call on this thread.
#[no_mangle]
pub extern "C" fn serveslot_last_error() -> *const c_char {
    LAST_ERROR.with(|e| e.borrow().as_ptr())
}

/// `SERVESLOT_ABI_VERSION` of the library (compare with the header's).
#[no_mangle]
pub extern "C" fn serveslot_abi_version() -> u32 {
    SERVESLOT_ABI_VERSION
}

/// Library version, e.g. "0.1.0" (static string).
#[no_mangle]
pub extern "C" fn serveslot_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr().cast()
}

/// # Safety
/// `p` is null or a NUL-terminated string valid for this call.
unsafe fn str_arg<'a>(p: *const c_char, what: &str) -> Option<&'a str> {
    if p.is_null() {
        set_error(format!("{what} is NULL"));
        return None;
    }
    // SAFETY: non-null and NUL-terminated per the C contract above.
    let s = unsafe { CStr::from_ptr(p) }.to_str().ok();
    if s.is_none() {
        set_error(format!("{what} is not UTF-8"));
    }
    s
}

fn null_handle<T>(what: &str) -> Option<T> {
    set_error(format!("{what} is NULL"));
    None
}

/// Copies `s` (truncated) into `dst` with a NUL.
fn put_str(dst: &mut [c_char], s: &str) {
    let n = s.len().min(dst.len() - 1);
    for (d, &b) in dst.iter_mut().zip(&s.as_bytes()[..n]) {
        *d = b as c_char;
    }
    dst[n] = 0;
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
    unsafe { serveslot_start_lossless(slots_dir, state_dir, std::ptr::null()) }
}

/// Like `serveslot_start`; `lossless_topics` (NULL, or a NULL-terminated
/// array) names topics the application publishes that are lossless: a
/// publish waits until every subscribing plugin has read the slot it would
/// overwrite (see `serveslot_publisher_set_timeout`).
///
/// # Safety
/// String arguments are NULL or NUL-terminated; `lossless_topics` is NULL
/// or points to such strings followed by NULL.
#[no_mangle]
pub unsafe extern "C" fn serveslot_start_lossless(
    slots_dir: *const c_char,
    state_dir: *const c_char,
    lossless_topics: *const *const c_char,
) -> *mut Host {
    // SAFETY: forwarded C contract.
    let Some(slots) = (unsafe { str_arg(slots_dir, "slots_dir") }) else {
        return std::ptr::null_mut();
    };
    let mut b = Host::builder(slots);
    if !state_dir.is_null() {
        // SAFETY: forwarded C contract.
        let Some(s) = (unsafe { str_arg(state_dir, "state_dir") }) else {
            return std::ptr::null_mut();
        };
        b = b.state_dir(s);
    }
    if !lossless_topics.is_null() {
        for i in 0.. {
            // SAFETY: the array is NULL-terminated per the contract.
            let t = unsafe { *lossless_topics.add(i) };
            if t.is_null() {
                break;
            }
            // SAFETY: forwarded C contract.
            let Some(t) = (unsafe { str_arg(t, "lossless topic") }) else {
                return std::ptr::null_mut();
            };
            b = b.lossless(t);
        }
    }
    match b.start() {
        Ok(h) => Box::into_raw(Box::new(h)),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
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
/// `host` is NULL or a live handle; `topic` is NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publisher_open(
    host: *const Host,
    topic: *const c_char,
) -> *mut Publisher {
    // SAFETY: caller passes a live handle (or NULL).
    let Some(h) = (unsafe { host.as_ref() }).or_else(|| null_handle("host")) else {
        return std::ptr::null_mut();
    };
    // SAFETY: forwarded C contract.
    let Some(t) = (unsafe { str_arg(topic, "topic") }) else {
        return std::ptr::null_mut();
    };
    match h.publisher(t) {
        Ok(p) => Box::into_raw(Box::new(p)),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Publishes `len` bytes: 0, 1 when a lossless topic stayed full for the
/// publisher's timeout (nothing written), or -1.
///
/// # Safety
/// `p` is NULL or a live publisher; `data` points to `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publish(
    p: *mut Publisher,
    data: *const u8,
    len: usize,
) -> c_int {
    // SAFETY: live handle from serveslot_publisher_open (or NULL).
    let Some(p) = (unsafe { p.as_mut() }).or_else(|| null_handle("publisher")) else {
        return -1;
    };
    if data.is_null() {
        set_error("data is NULL");
        return -1;
    }
    // SAFETY: `data` is valid for `len` bytes per the contract.
    let buf = unsafe { std::slice::from_raw_parts(data, len) };
    match p.send(buf) {
        Ok(_) => 0,
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => 1,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

/// Lends the next ring slot for a record of `len` bytes, written in place
/// through `*ptr` (stale bytes of an older record until written) and
/// published by `serveslot_publish_commit`, or dropped by
/// `serveslot_publish_abort`. Returns 0, 1 when a lossless topic stayed
/// full for the publisher's timeout (nothing lent), or -1 (also while a
/// slot is already lent).
///
/// # Safety
/// `p` is NULL or a live publisher; `ptr` is NULL or writable. `*ptr` is
/// valid until the commit, abort or close of `p`.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publish_begin(
    p: *mut Publisher,
    len: usize,
    ptr: *mut *mut u8,
) -> c_int {
    // SAFETY: live handle from serveslot_publisher_open (or NULL).
    let Some(p) = (unsafe { p.as_mut() }).or_else(|| null_handle("publisher")) else {
        return -1;
    };
    if ptr.is_null() {
        set_error("ptr is NULL");
        return -1;
    }
    match p.begin_loan(len) {
        Ok(slot) => {
            // SAFETY: `ptr` is non-null and writable per the contract.
            unsafe { *ptr = slot.as_mut_ptr() };
            0
        }
        Err(e) if e.kind() == std::io::ErrorKind::TimedOut => 1,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

/// Publishes the slot lent by `serveslot_publish_begin`; 0 or -1.
///
/// # Safety
/// `p` is NULL or a live publisher.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publish_commit(p: *mut Publisher) -> c_int {
    // SAFETY: live handle from serveslot_publisher_open (or NULL).
    let Some(p) = (unsafe { p.as_mut() }).or_else(|| null_handle("publisher")) else {
        return -1;
    };
    match p.commit_loan() {
        Ok(_) => 0,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

/// Drops the slot lent by `serveslot_publish_begin` unpublished.
///
/// # Safety
/// `p` is NULL or a live publisher.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publish_abort(p: *mut Publisher) {
    // SAFETY: live handle from serveslot_publisher_open (or NULL).
    if let Some(p) = unsafe { p.as_mut() } {
        p.abort_loan();
    }
}

/// How long `serveslot_publish` waits for room on a lossless topic:
/// `timeout_ms`, or as long as it takes for `UINT32_MAX` (the default).
/// 0 or -1.
///
/// # Safety
/// `p` is NULL or a live publisher.
#[no_mangle]
pub unsafe extern "C" fn serveslot_publisher_set_timeout(
    p: *mut Publisher,
    timeout_ms: u32,
) -> c_int {
    // SAFETY: live handle from serveslot_publisher_open (or NULL).
    let Some(p) = (unsafe { p.as_mut() }).or_else(|| null_handle("publisher")) else {
        return -1;
    };
    p.set_send_timeout((timeout_ms != u32::MAX).then(|| Duration::from_millis(timeout_ms.into())));
    0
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
/// `host` is NULL or a live handle; `topic` is NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn serveslot_subscriber_open(
    host: *const Host,
    topic: *const c_char,
) -> *mut Subscriber {
    // SAFETY: caller passes a live handle (or NULL).
    let Some(h) = (unsafe { host.as_ref() }).or_else(|| null_handle("host")) else {
        return std::ptr::null_mut();
    };
    // SAFETY: forwarded C contract.
    let Some(t) = (unsafe { str_arg(topic, "topic") }) else {
        return std::ptr::null_mut();
    };
    match h.subscriber(t) {
        Ok(s) => Box::into_raw(Box::new(s)),
        Err(e) => {
            set_error(e);
            std::ptr::null_mut()
        }
    }
}

/// Copies the next record into `buf` (at most `cap` bytes). Returns its
/// length, 0 after `timeout_ms` without a record, -1 on error.
///
/// # Safety
/// `s` is NULL or a live subscriber; `buf` points to `cap` writable bytes.
#[no_mangle]
pub unsafe extern "C" fn serveslot_recv(
    s: *mut Subscriber,
    buf: *mut u8,
    cap: usize,
    timeout_ms: u32,
) -> isize {
    // SAFETY: live handle from serveslot_subscriber_open (or NULL).
    let Some(s) = (unsafe { s.as_mut() }).or_else(|| null_handle("subscriber")) else {
        return -1;
    };
    if buf.is_null() {
        set_error("buf is NULL");
        return -1;
    }
    // SAFETY: `buf` is valid for `cap` bytes per the contract.
    let out = unsafe { std::slice::from_raw_parts_mut(buf, cap) };
    match s.recv_timeout(out, Duration::from_millis(u64::from(timeout_ms))) {
        Some(n) => n as isize,
        None => 0,
    }
}

/// Lends the next record in place: `*ptr` and `*len` describe it until
/// `serveslot_recv_end`. Returns 1, 0 after `timeout_ms` without a record,
/// or -1 (also while a record is already lent). The bytes are shared memory
/// the publishing plugin can write: copy what you validate.
///
/// # Safety
/// `s` is NULL or a live subscriber; `ptr` and `len` are NULL or writable.
/// `*ptr` is valid until the end or close of `s`.
#[no_mangle]
pub unsafe extern "C" fn serveslot_recv_begin(
    s: *mut Subscriber,
    ptr: *mut *const u8,
    len: *mut usize,
    timeout_ms: u32,
) -> c_int {
    // SAFETY: live handle from serveslot_subscriber_open (or NULL).
    let Some(s) = (unsafe { s.as_mut() }).or_else(|| null_handle("subscriber")) else {
        return -1;
    };
    if ptr.is_null() || len.is_null() {
        set_error("ptr or len is NULL");
        return -1;
    }
    match s.begin_borrow(Duration::from_millis(u64::from(timeout_ms))) {
        Ok(Some(rec)) => {
            // SAFETY: both are non-null and writable per the contract.
            unsafe {
                *ptr = rec.as_ptr();
                *len = rec.len();
            }
            1
        }
        Ok(None) => 0,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

/// Moves past the record lent by `serveslot_recv_begin`: 1 if it was
/// intact, 0 if the publisher overwrote it meanwhile (counted in
/// `serveslot_lost`), -1 if none is lent.
///
/// # Safety
/// `s` is NULL or a live subscriber.
#[no_mangle]
pub unsafe extern "C" fn serveslot_recv_end(s: *mut Subscriber) -> c_int {
    // SAFETY: live handle from serveslot_subscriber_open (or NULL).
    let Some(s) = (unsafe { s.as_mut() }).or_else(|| null_handle("subscriber")) else {
        return -1;
    };
    match s.end_borrow() {
        Ok(ok) => c_int::from(ok),
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

/// Records of this subscriber overwritten before it read them.
///
/// # Safety
/// `s` is NULL or a live subscriber.
#[no_mangle]
pub unsafe extern "C" fn serveslot_lost(s: *const Subscriber) -> u64 {
    // SAFETY: live handle from serveslot_subscriber_open (or NULL).
    unsafe { s.as_ref() }.map_or(0, Subscriber::lost)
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

/// Takes the next plugin event, waiting up to `timeout_ms` (0: no wait).
/// Returns 1 and fills `ev`, 0 when there is none, -1 on error.
///
/// # Safety
/// `host` is NULL or live; `ev` is NULL or writable.
#[no_mangle]
pub unsafe extern "C" fn serveslot_next_event(
    host: *const Host,
    ev: *mut serveslot_event,
    timeout_ms: u32,
) -> c_int {
    // SAFETY: live handle (or NULL).
    let Some(h) = (unsafe { host.as_ref() }).or_else(|| null_handle("host")) else {
        return -1;
    };
    // SAFETY: writable per the contract (or NULL).
    let Some(out) = (unsafe { ev.as_mut() }).or_else(|| null_handle("ev")) else {
        return -1;
    };
    let got = if timeout_ms == 0 {
        h.events().try_recv().ok()
    } else {
        h.events()
            .recv_timeout(Duration::from_millis(u64::from(timeout_ms)))
            .ok()
    };
    let Some(e) = got else {
        return 0;
    };
    out.restarts = 0;
    out.pid = 0;
    out.exit_code = -1;
    out.signal = 0;
    out.oom = 0;
    out.reason[0] = 0;
    let name = match &e {
        Event::Started {
            name,
            pid,
            restarts,
        } => {
            out.kind = SERVESLOT_STARTED;
            out.pid = *pid as c_int;
            out.restarts = *restarts as c_int;
            name
        }
        Event::Exited {
            name,
            exit,
            restarts,
        } => {
            out.kind = SERVESLOT_EXITED;
            out.restarts = *restarts as c_int;
            match exit {
                Some(Exit::Code(c)) => out.exit_code = *c,
                Some(Exit::Signal(s)) => out.signal = *s,
                Some(Exit::OutOfMemory) => out.oom = 1,
                None => {}
            }
            name
        }
        Event::Failed { name, reason } => {
            out.kind = SERVESLOT_FAILED;
            put_str(&mut out.reason, reason);
            name
        }
        Event::Done { name } => {
            out.kind = SERVESLOT_DONE;
            out.exit_code = 0;
            name
        }
    };
    put_str(&mut out.name, name);
    1
}

/// Plugin states (`serveslot_status.state`).
pub const SERVESLOT_RUNNING: c_int = 1;
pub const SERVESLOT_BACKOFF: c_int = 2;
pub const SERVESLOT_STATE_FAILED: c_int = 3;
pub const SERVESLOT_STATE_DONE: c_int = 4;
pub const SERVESLOT_STOPPED: c_int = 5;

/// One plugin's current state.
#[repr(C)]
#[allow(non_camel_case_types)]
pub struct serveslot_status {
    pub state: c_int,
    /// Process id (RUNNING), else 0.
    pub pid: c_int,
    pub restarts: c_int,
    pub name: [c_char; SERVESLOT_NAME_MAX],
    /// Why it was left stopped (FAILED), else empty.
    pub reason: [c_char; SERVESLOT_REASON_MAX],
}

/// Fills up to `cap` entries of `out` (may be NULL when `cap` is 0) and
/// returns how many plugins there are (more than `cap`: call again with
/// room for all), or -1 on error.
///
/// # Safety
/// `host` is NULL or live; `out` points to `cap` writable entries.
#[no_mangle]
pub unsafe extern "C" fn serveslot_status_get(
    host: *const Host,
    out: *mut serveslot_status,
    cap: usize,
) -> isize {
    // SAFETY: live handle (or NULL).
    let Some(h) = (unsafe { host.as_ref() }).or_else(|| null_handle("host")) else {
        return -1;
    };
    if out.is_null() && cap > 0 {
        set_error("out is NULL");
        return -1;
    }
    let all = h.status();
    for (i, s) in all.iter().take(cap).enumerate() {
        // SAFETY: i < cap entries are writable per the contract.
        let o = unsafe { &mut *out.add(i) };
        o.pid = 0;
        o.restarts = s.restarts as c_int;
        o.reason[0] = 0;
        o.state = match &s.state {
            crate::State::Running { pid } => {
                o.pid = *pid as c_int;
                SERVESLOT_RUNNING
            }
            crate::State::Backoff => SERVESLOT_BACKOFF,
            crate::State::Failed(r) => {
                put_str(&mut o.reason, r);
                SERVESLOT_STATE_FAILED
            }
            crate::State::Done => SERVESLOT_STATE_DONE,
            crate::State::Stopped => SERVESLOT_STOPPED,
        };
        put_str(&mut o.name, &s.name);
    }
    all.len() as isize
}

/// Installs the signed package `package` (a `.slot` file) into the host's
/// slots folder and starts it (or moves the running plugin to the new
/// version). `trust_dir` holds the trusted public keys (`*.pub`). Returns 0
/// once the plugin runs, -1 on error.
///
/// # Safety
/// `host` is NULL or live; strings are NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn serveslot_install(
    host: *const Host,
    package: *const c_char,
    trust_dir: *const c_char,
) -> c_int {
    // SAFETY: live handle (or NULL).
    let Some(h) = (unsafe { host.as_ref() }).or_else(|| null_handle("host")) else {
        return -1;
    };
    // SAFETY: forwarded C contract.
    let (Some(pkg), Some(dir)) = (unsafe { str_arg(package, "package") }, unsafe {
        str_arg(trust_dir, "trust_dir")
    }) else {
        return -1;
    };
    let result = crate::Trust::from_dir(std::path::Path::new(dir))
        .map_err(std::io::Error::other)
        .and_then(|t| h.install(std::path::Path::new(pkg), &t));
    match result {
        Ok(_) => 0,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}

/// Stops plugin `name` and deletes its installed slot. 0 or -1.
///
/// # Safety
/// `host` is NULL or live; `name` is NULL or NUL-terminated.
#[no_mangle]
pub unsafe extern "C" fn serveslot_remove(host: *const Host, name: *const c_char) -> c_int {
    // SAFETY: live handle (or NULL).
    let Some(h) = (unsafe { host.as_ref() }).or_else(|| null_handle("host")) else {
        return -1;
    };
    // SAFETY: forwarded C contract.
    let Some(name) = (unsafe { str_arg(name, "name") }) else {
        return -1;
    };
    match h.remove(name) {
        Ok(()) => 0,
        Err(e) => {
            set_error(e);
            -1
        }
    }
}
