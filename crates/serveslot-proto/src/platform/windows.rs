//! Windows (faz-3/02a, D-034): a duplex byte-mode named pipe as the control
//! channel (messages framed by their length, see [`STREAM`]), anonymous
//! sections as shared memory, and handles duplicated into the receiving
//! process instead of `SCM_RIGHTS`.
//!
//! [`wait`]/[`wake_all`] use event objects (faz-3/03, D-036):
//! `WaitOnAddress` only works between threads of one process. The runtime
//! creates two manual-reset events per topic and grants them with the
//! ring; each process registers its handles for the word they belong to
//! ([`register_waker`]). A word without an event falls back to polling.

use std::collections::HashMap;
use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, BorrowedHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
use windows_sys::Win32::Foundation::{
    DuplicateHandle, GetLastError, DUPLICATE_SAME_ACCESS, ERROR_PIPE_CONNECTED, GENERIC_READ,
    GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, PAGE_READWRITE, SECTION_QUERY,
};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, SetNamedPipeHandleState,
    NAMED_PIPE_MODE, PIPE_READMODE_BYTE, PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_TYPE_MESSAGE, PIPE_WAIT,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, ResetEvent, SetEvent, WaitForSingleObject,
};

use crate::os::{BorrowedFd, OwnedFd};

/// The control channel is a byte stream: `wire` frames each message by its
/// 4-byte length prefix and appends the duplicated handle values.
pub const STREAM: bool = true;

/// Pipe buffer size of each direction.
const PIPE_BUFFER: u32 = 64 * 1024;

/// Handles are created non-inheritable; children get only the handles the
/// runtime lists for them (faz-3/02c).
pub fn set_cloexec(_fd: impl crate::os::AsFd) -> io::Result<()> {
    Ok(())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Takes ownership of a handle a Win32 call returned; `invalid` is that
/// call's failure value (null or `INVALID_HANDLE_VALUE`).
#[allow(unsafe_code)]
fn owned(h: HANDLE, invalid: HANDLE) -> io::Result<OwnedHandle> {
    if h == invalid {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: FFI boundary; `h` is a fresh, valid handle nobody else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(h as RawHandle) })
}

fn unique_pipe_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!(r"\\.\pipe\serveslot-{}-{n:x}-{t:x}", std::process::id())
}

/// A connected pair of control channel ends: the server and the client end
/// of a duplex byte-mode named pipe, both opened by this process,
/// non-inheritable. The pipe has one instance, refuses remote clients, and
/// the client is checked to be this process (nobody else got in between).
pub fn control_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    pipe_pair(PIPE_TYPE_BYTE | PIPE_READMODE_BYTE)
}

/// Like [`control_pair`], but message-mode: each write is read back as one
/// packet (the fake devices' channel, `SOCK_SEQPACKET` on Unix).
#[allow(unsafe_code)]
pub fn packet_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let (server, client) = pipe_pair(PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE)?;
    let mode: NAMED_PIPE_MODE = PIPE_READMODE_MESSAGE;
    // SAFETY: FFI boundary; valid pipe handle and mode pointer.
    let ok = unsafe {
        SetNamedPipeHandleState(
            client.as_raw_handle() as HANDLE,
            &mode,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((server, client))
}

#[allow(unsafe_code)]
fn pipe_pair(mode: NAMED_PIPE_MODE) -> io::Result<(OwnedFd, OwnedFd)> {
    let name = wide(&unique_pipe_name());
    // SAFETY: FFI boundary; `name` is a NUL-terminated UTF-16 string that
    // outlives both calls; null security attributes mean the default DACL
    // and a non-inheritable handle.
    let server = owned(
        unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                mode | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                PIPE_BUFFER,
                PIPE_BUFFER,
                0,
                std::ptr::null(),
            )
        },
        INVALID_HANDLE_VALUE,
    )?;
    // SAFETY: as above.
    let client = owned(
        unsafe {
            CreateFileW(
                name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        },
        INVALID_HANDLE_VALUE,
    )?;
    // SAFETY: FFI boundary; `server` is a valid pipe handle, no overlapped I/O.
    let ok = unsafe { ConnectNamedPipe(server.as_raw_handle() as HANDLE, std::ptr::null_mut()) };
    // SAFETY: FFI boundary; reads the calling thread's last error.
    if ok == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
        return Err(io::Error::last_os_error());
    }
    let mut pid = 0u32;
    // SAFETY: FFI boundary; `pid` is a valid out pointer.
    let ok = unsafe { GetNamedPipeClientProcessId(server.as_raw_handle() as HANDLE, &mut pid) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if pid != std::process::id() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "another process connected to the control pipe",
        ));
    }
    Ok((server, client))
}

/// Process each control channel end sends its handles to, keyed by the
/// end's handle value. Ends without an entry send into this process.
fn peers() -> &'static Mutex<HashMap<usize, OwnedHandle>> {
    static PEERS: std::sync::OnceLock<Mutex<HashMap<usize, OwnedHandle>>> =
        std::sync::OnceLock::new();
    PEERS.get_or_init(Default::default)
}

/// Handles sent through `sock` from now on go to `process` (a handle with
/// `PROCESS_DUP_HANDLE`, e.g. the plugin's process handle). The runtime
/// calls this for every plugin's control channel and [`forget_peer`] when
/// the channel is closed, so a reused handle value never points at an old
/// plugin.
pub fn set_peer(sock: BorrowedFd<'_>, process: BorrowedFd<'_>) -> io::Result<()> {
    let p = process.try_clone_to_owned()?;
    peers()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(sock.as_raw_handle() as usize, p);
    Ok(())
}

/// Removes the entry [`set_peer`] made for `sock`.
pub fn forget_peer(sock: BorrowedFd<'_>) {
    peers()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&(sock.as_raw_handle() as usize));
}

/// Duplicates `h` (same access rights) into the process registered for
/// `sock` and returns its value there. The duplicate belongs to that
/// process: if the message never arrives it stays open there until the
/// process exits.
#[allow(unsafe_code)]
pub fn duplicate_for(sock: BorrowedFd<'_>, h: BorrowedHandle<'_>) -> io::Result<u64> {
    let peers = peers().lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: FFI boundary; the pseudo handle needs no closing.
    let target = peers
        .get(&(sock.as_raw_handle() as usize))
        .map_or(unsafe { GetCurrentProcess() }, |p| {
            p.as_raw_handle() as HANDLE
        });
    let mut out: HANDLE = std::ptr::null_mut();
    // SAFETY: FFI boundary; `h` and `target` are valid handles for the
    // duration of the call, `out` is a valid out pointer.
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            h.as_raw_handle() as HANDLE,
            target,
            &mut out,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(out as usize as u64)
}

/// Takes ownership of a handle value received in a message (duplicated
/// into this process by the sender).
#[allow(unsafe_code)]
pub fn received_handle(value: u64) -> io::Result<OwnedFd> {
    if value == 0 || value as usize as HANDLE == INVALID_HANDLE_VALUE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "bad handle value",
        ));
    }
    // SAFETY: FFI boundary; the sender duplicated this handle into our
    // process for us alone, so we are its only owner.
    Ok(unsafe { OwnedHandle::from_raw_handle(value as usize as *mut c_void) })
}

/// An anonymous section of `len` bytes backed by the paging file. Its size
/// never changes, so `fixed` makes no difference here.
#[allow(unsafe_code)]
pub fn shared_memory(_name: &str, len: u64, _fixed: bool) -> io::Result<OwnedFd> {
    // SAFETY: FFI boundary; no file, default security, no name.
    owned(
        unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                (len >> 32) as u32,
                len as u32,
                std::ptr::null(),
            )
        },
        std::ptr::null_mut(),
    )
}

/// [`shared_memory`] plus a handle of the same section that can only be
/// mapped for reading (`FILE_MAP_READ`): a subscriber holding it cannot map
/// the section writable.
#[allow(unsafe_code)]
pub fn shared_memory_ro(name: &str, len: u64) -> io::Result<(OwnedFd, OwnedFd)> {
    let rw = shared_memory(name, len, true)?;
    let mut ro: HANDLE = std::ptr::null_mut();
    // SAFETY: FFI boundary; `rw` is a valid section handle, `ro` a valid
    // out pointer; the duplicate gets only the rights asked for.
    let ok = unsafe {
        DuplicateHandle(
            GetCurrentProcess(),
            rw.as_raw_handle() as HANDLE,
            GetCurrentProcess(),
            &mut ro,
            FILE_MAP_READ | SECTION_QUERY,
            0,
            0,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((rw, owned(ro, std::ptr::null_mut())?))
}

/// Longest single sleep on an event. A waiter resets the event before it
/// re-checks its word, so another waiter on the same word can clear a wake
/// meant for both in a window of a few instructions; the slice bounds the
/// delay that race can cause (D-036). Callers re-check their state anyway.
const WAIT_SLICE: Duration = Duration::from_millis(2);
/// Longest slice on an idle word (faz-7/03, D-081): each slice that runs
/// out doubles the next one, so an idle waiter wakes about 10 times a
/// second instead of 500; the first wake-up that arrives in time brings
/// it back to `WAIT_SLICE`.
const IDLE_SLICE: Duration = Duration::from_millis(100);

/// A manual-reset, unnamed, non-inheritable event: a wake-up for one word
/// of a topic's signal page, granted to plugins like any other handle.
#[allow(unsafe_code)]
pub fn event() -> io::Result<OwnedFd> {
    // SAFETY: FFI boundary; no attributes, manual reset, not signaled, no name.
    let h = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    owned(h, std::ptr::null_mut())
}

/// Signals an event made by [`event`] directly (for a waker that has no
/// mapping of the word, e.g. the runtime freeing a cursor).
#[allow(unsafe_code)]
pub fn set_event(e: BorrowedFd<'_>) {
    // SAFETY: FFI boundary; `e` is a valid event handle.
    unsafe { SetEvent(e.as_raw_handle() as HANDLE) };
}

type Wakers = RwLock<HashMap<usize, Arc<OwnedHandle>>>;

fn wakers() -> &'static Wakers {
    static W: std::sync::OnceLock<Wakers> = std::sync::OnceLock::new();
    W.get_or_init(Default::default)
}

/// From now on [`wait`] and [`wake_all`] on `word` (an address in this
/// process's mapping) use `event`. Call [`unregister_waker`] before the
/// mapping goes away.
pub fn register_waker(word: &AtomicU32, event: OwnedFd) {
    wakers()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(word as *const AtomicU32 as usize, Arc::new(event));
}

pub fn unregister_waker(word: &AtomicU32) {
    wakers()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&(word as *const AtomicU32 as usize));
}

fn waker(word: &AtomicU32) -> Option<Arc<OwnedHandle>> {
    wakers()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(&(word as *const AtomicU32 as usize))
        .cloned()
}

/// Wait counters of this process (faz-3/08a): calls, calls that blocked
/// in the kernel, blocks that ended by the slice running out.
static WAITS: [AtomicU64; 3] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

/// (waits, kernel blocks, slice timeouts) since the process started.
pub fn wait_stats() -> [u64; 3] {
    WAITS.each_ref().map(|c| c.load(Ordering::Relaxed))
}

/// Checks of the word before blocking: a wake-up through the kernel costs
/// up to a few times the record on some hosts (EPYC 9V74: 64 KiB records
/// 5.5 GB/s without, 29-37 GB/s with 1000; faz-3/08a, D-048).
/// `SERVESLOT_WAIT_SPIN` overrides it (0: never spin).
const DEFAULT_SPIN: u32 = 1000;

fn spin_budget() -> u32 {
    static N: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("SERVESLOT_WAIT_SPIN")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_SPIN)
    })
}

thread_local! {
    /// Waits of this thread in a row that ran out their slice: the topic
    /// is idle, so the next wait blocks at once instead of spinning, and
    /// for a longer slice.
    static IDLE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Blocks while `word` holds `expected`, at most `timeout` (no limit with
/// `None`). Spurious wake-ups are possible: callers re-check their state.
#[allow(unsafe_code)]
pub fn wait(word: &AtomicU32, expected: u32, timeout: Option<Duration>) {
    let Some(ev) = waker(word) else {
        return poll(word, expected, timeout);
    };
    WAITS[0].fetch_add(1, Ordering::Relaxed);
    let idle = IDLE.get();
    if idle == 0 {
        for _ in 0..spin_budget() {
            if word.load(Ordering::Acquire) != expected {
                return;
            }
            std::hint::spin_loop();
        }
    }
    let h = ev.as_raw_handle() as HANDLE;
    // Clear an old wake first, then look: a wake after this point leaves
    // the event set, a wake before it is visible in the word.
    // SAFETY: FFI boundary; `h` stays valid while `ev` lives.
    unsafe { ResetEvent(h) };
    if word.load(Ordering::SeqCst) != expected {
        return;
    }
    WAITS[1].fetch_add(1, Ordering::Relaxed);
    let slice = (WAIT_SLICE * (1 << idle.min(6))).min(IDLE_SLICE);
    let slice = timeout.map_or(slice, |t| t.min(slice));
    // SAFETY: as above.
    let timed_out =
        unsafe { WaitForSingleObject(h, slice.as_millis().max(1) as u32) } == WAIT_TIMEOUT;
    if timed_out {
        WAITS[2].fetch_add(1, Ordering::Relaxed);
    }
    IDLE.set(if timed_out { idle.saturating_add(1) } else { 0 });
}

/// Wakes every process waiting on `word` (through its event).
#[allow(unsafe_code)]
pub fn wake_all(word: &AtomicU32) {
    if let Some(ev) = waker(word) {
        // SAFETY: FFI boundary; the handle stays valid while `ev` lives.
        unsafe { SetEvent(ev.as_raw_handle() as HANDLE) };
    }
}

/// Words without an event (e.g. memory a test or benchmark set up itself):
/// spin briefly, then sleep in short steps.
fn poll(word: &AtomicU32, expected: u32, timeout: Option<Duration>) {
    let end = timeout.map(|t| Instant::now() + t);
    let mut spins = 0u32;
    while word.load(Ordering::Acquire) == expected {
        if end.is_some_and(|e| Instant::now() >= e) {
            return;
        }
        if spins < 64 {
            spins += 1;
            std::hint::spin_loop();
        } else if spins < 128 {
            spins += 1;
            std::thread::yield_now();
        } else {
            std::thread::sleep(Duration::from_micros(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::AsFd;
    use windows_sys::Win32::System::Memory::{
        MapViewOfFile, UnmapViewOfFile, FILE_MAP_WRITE, MEMORY_MAPPED_VIEW_ADDRESS,
    };

    #[allow(unsafe_code)]
    fn map(h: &OwnedHandle, access: u32, len: usize) -> Option<MEMORY_MAPPED_VIEW_ADDRESS> {
        // SAFETY: FFI boundary; valid section handle, view of `len` bytes.
        let v = unsafe { MapViewOfFile(h.as_raw_handle() as HANDLE, access, 0, 0, len) };
        (!v.Value.is_null()).then_some(v)
    }

    #[test]
    #[allow(unsafe_code)]
    fn read_only_handle_cannot_map_writable() {
        let (rw, ro) = shared_memory_ro("t", 4096).unwrap();
        let w = map(&rw, FILE_MAP_WRITE, 4096).expect("rw maps writable");
        // SAFETY: the view is 4096 bytes and writable.
        unsafe { *(w.Value as *mut u8) = 42 };
        assert!(map(&ro, FILE_MAP_WRITE, 4096).is_none());
        let r = map(&ro, FILE_MAP_READ, 4096).expect("ro maps readable");
        // SAFETY: the view is 4096 bytes and readable.
        assert_eq!(unsafe { *(r.Value as *const u8) }, 42);
        // SAFETY: both views came from MapViewOfFile above.
        unsafe {
            UnmapViewOfFile(w);
            UnmapViewOfFile(r);
        }
    }

    #[test]
    fn packet_pair_keeps_message_boundaries() {
        use std::io::{Read, Write};
        let (a, b) = packet_pair().unwrap();
        let mut a = std::fs::File::from(a);
        let mut b = std::fs::File::from(b);
        a.write_all(b"one").unwrap();
        a.write_all(b"three").unwrap();
        let mut buf = [0u8; 16];
        assert_eq!(b.read(&mut buf).unwrap(), 3);
        assert_eq!(b.read(&mut buf).unwrap(), 5);
        b.write_all(b"ok").unwrap();
        assert_eq!(a.read(&mut buf).unwrap(), 2);
    }

    #[test]
    fn wait_returns_on_timeout_and_on_change() {
        let w = AtomicU32::new(1);
        let t = Instant::now();
        wait(&w, 1, Some(Duration::from_millis(5)));
        assert!(t.elapsed() >= Duration::from_millis(5));
        wait(&w, 0, None);
    }

    /// A registered word: a waiter blocked on its event wakes on
    /// `wake_all` from another thread (through a second handle of the
    /// event, as a plugin holds its own duplicate).
    #[test]
    fn registered_word_wakes_through_its_event() {
        let ev = event().unwrap();
        let w: &'static AtomicU32 = Box::leak(Box::new(AtomicU32::new(0)));
        register_waker(w, ev.try_clone().unwrap());
        let waiter = std::thread::spawn(move || {
            let t = Instant::now();
            while w.load(Ordering::SeqCst) == 0 {
                wait(w, 0, Some(Duration::from_secs(5)));
            }
            t.elapsed()
        });
        std::thread::sleep(Duration::from_millis(20));
        w.store(1, Ordering::SeqCst);
        wake_all(w);
        let took = waiter.join().unwrap();
        assert!(took < Duration::from_secs(1), "{took:?}");
        // `wake_all` sets the event itself (another process would see it).
        // Checked once the waiter is gone: a waiter entering its next slice
        // resets the event first, so checking the first wake-up races.
        wake_all(w);
        // SAFETY: FFI boundary; valid event handle.
        #[allow(unsafe_code)]
        let r = unsafe { WaitForSingleObject(ev.as_raw_handle() as HANDLE, 0) };
        assert_eq!(r, windows_sys::Win32::Foundation::WAIT_OBJECT_0);
        unregister_waker(w);
        assert!(waker(w).is_none());
    }

    const CHILD_ENV: &str = "SERVESLOT_PROTO_TEST_CHILD";

    /// The capability model across processes (D-034): the parent sends a
    /// read-only section handle through the control pipe to a child
    /// process; the child maps it, reads the byte the parent wrote, cannot
    /// map it writable, and answers with what it saw.
    #[test]
    #[allow(unsafe_code)]
    fn handle_reaches_child_process() {
        use crate::msg::{Kind, Msg};
        use std::os::windows::io::AsHandle;
        use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};

        if let Ok(v) = std::env::var(CHILD_ENV) {
            // Child: the control pipe's handle value is in the environment.
            let sock = received_handle(v.parse().unwrap()).unwrap();
            let (m, fds) = crate::wire::recv(&sock).unwrap().unwrap();
            assert!(matches!(m, Msg::Open { .. }));
            let sec = &fds[0];
            let byte = map(sec, FILE_MAP_READ, 4096)
                // SAFETY: a successful map of at least 4096 readable bytes.
                .map(|r| unsafe { *(r.Value as *const u8) })
                .unwrap_or(0);
            let writable = map(sec, FILE_MAP_WRITE, 4096).is_some();
            let version = u32::from(byte) | if writable { 0x100 } else { 0 };
            crate::wire::send(&sock, &Msg::Hello { version }, &[]).unwrap();
            return;
        }
        let (rw, ro) = shared_memory_ro("t", 4096).unwrap();
        let w = map(&rw, FILE_MAP_WRITE, 4096).unwrap();
        // SAFETY: the view is 4096 bytes and writable.
        unsafe { *(w.Value as *mut u8) = 7 };
        let (server, client) = control_pair().unwrap();
        // SAFETY: FFI boundary; the child must inherit the client end.
        assert_ne!(
            unsafe {
                SetHandleInformation(
                    client.as_raw_handle() as HANDLE,
                    HANDLE_FLAG_INHERIT,
                    HANDLE_FLAG_INHERIT,
                )
            },
            0
        );
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "platform::windows::tests::handle_reaches_child_process",
                "--nocapture",
            ])
            .env(CHILD_ENV, (client.as_raw_handle() as usize).to_string())
            .spawn()
            .unwrap();
        drop(client);
        set_peer(server.as_fd(), child.as_handle()).unwrap();
        let open = Msg::Open {
            kind: Kind::Subscribe,
            topic: "t".into(),
        };
        crate::wire::send(&server, &open, &[ro.as_fd()]).unwrap();
        let (reply, _) = crate::wire::recv(&server).unwrap().expect("child answered");
        forget_peer(server.as_fd());
        assert!(child.wait().unwrap().success());
        assert_eq!(
            reply,
            Msg::Hello { version: 7 },
            "child read 7, could not map writable"
        );
        // SAFETY: the view came from MapViewOfFile above.
        unsafe { UnmapViewOfFile(w) };
    }
}
