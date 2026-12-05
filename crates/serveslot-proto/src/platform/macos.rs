//! macOS: stream socket pairs (AF_UNIX has no `SOCK_SEQPACKET` here; the
//! messages carry their own length, see [`STREAM`]), POSIX shared memory
//! unlinked at once, and `__ulock_wait`/`__ulock_wake` on shared words.

use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use rustix::io::FdFlags;
use rustix::net::{RecvFlags, SendFlags};

/// The control socket is a byte stream: `wire` frames messages by their
/// 4-byte length prefix.
pub const STREAM: bool = true;

/// No `MSG_NOSIGNAL` on macOS: [`control_pair`] sets `SO_NOSIGPIPE`.
pub const SEND_FLAGS: SendFlags = SendFlags::empty();

/// No `MSG_CMSG_CLOEXEC` on macOS: [`set_cloexec`] is applied to received fds.
pub const RECV_FLAGS: RecvFlags = RecvFlags::empty();

/// Marks a received fd close-on-exec (there is a short window in which a
/// concurrent fork+exec in this process could inherit it).
pub fn set_cloexec(fd: impl AsFd) -> io::Result<()> {
    Ok(rustix::io::fcntl_setfd(fd, FdFlags::CLOEXEC)?)
}

/// A connected pair of stream sockets; close-on-exec, no `SIGPIPE`.
pub fn control_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    let (a, b) = rustix::net::socketpair(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::STREAM,
        rustix::net::SocketFlags::empty(),
        None,
    )?;
    for fd in [&a, &b] {
        set_cloexec(fd)?;
        rustix::net::sockopt::set_socket_nosigpipe(fd, true)?;
    }
    Ok((a, b))
}

fn unique_name(name: &str) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    // PSHMNAMLEN is 31: keep it short; the name is unlinked right away.
    let tag: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(6)
        .collect();
    format!("/ss{}.{n:x}.{t:x}.{tag}", std::process::id())
        .chars()
        .take(31)
        .collect()
}

fn create(name: &str, len: u64) -> io::Result<(String, OwnedFd)> {
    use rustix::shm::{self, Mode, OFlags};
    let n = unique_name(name);
    let fd = shm::open(
        n.as_str(),
        OFlags::CREATE | OFlags::EXCL | OFlags::RDWR,
        Mode::from_raw_mode(0o600),
    )?;
    let res = rustix::fs::ftruncate(&fd, len)
        .and_then(|()| rustix::io::fcntl_setfd(&fd, FdFlags::CLOEXEC));
    if let Err(e) = res {
        let _ = shm::unlink(n.as_str());
        return Err(e.into());
    }
    Ok((n, fd))
}

/// An anonymous shared memory object of `len` bytes, close-on-exec. Its
/// size cannot change after the first `ftruncate` on macOS, so it is always
/// fixed.
pub fn shared_memory(name: &str, len: u64, _fixed: bool) -> io::Result<OwnedFd> {
    let (n, fd) = create(name, len)?;
    let _ = rustix::shm::unlink(n.as_str());
    Ok(fd)
}

/// [`shared_memory`] plus a read-only descriptor of the same object.
pub fn shared_memory_ro(name: &str, len: u64) -> io::Result<(OwnedFd, OwnedFd)> {
    use rustix::shm::{self, Mode, OFlags};
    let (n, fd) = create(name, len)?;
    let ro = shm::open(n.as_str(), OFlags::RDONLY, Mode::empty());
    let _ = shm::unlink(n.as_str());
    let ro = ro?;
    set_cloexec(&ro)?;
    Ok((fd, ro))
}

// `__ulock_wait`/`__ulock_wake` (libSystem, macOS 10.12+): the primitive
// behind libc++'s and Rust std's waiting on macOS. `os_sync_wait_on_address`
// (14.4+) is the documented successor; ulock keeps older systems working.
const UL_COMPARE_AND_WAIT_SHARED: u32 = 3;
const ULF_WAKE_ALL: u32 = 0x0000_0100;

extern "C" {
    fn __ulock_wait(
        operation: u32,
        addr: *mut core::ffi::c_void,
        value: u64,
        timeout_us: u32,
    ) -> i32;
    fn __ulock_wake(operation: u32, addr: *mut core::ffi::c_void, wake_value: u64) -> i32;
}

/// Blocks while `word` holds `expected`, at most `timeout` (no limit with
/// `None`). Spurious wake-ups are possible: callers re-check their state.
#[allow(unsafe_code)]
pub fn wait(word: &AtomicU32, expected: u32, timeout: Option<Duration>) {
    // 0 means "no timeout" to ulock, so a requested 0 becomes 1 µs.
    let us = timeout.map_or(0, |t| t.as_micros().clamp(1, u128::from(u32::MAX)) as u32);
    // SAFETY: FFI boundary. `word` is a live, aligned u32 (in shared
    // memory); the kernel only compares it with `expected` and sleeps.
    unsafe {
        __ulock_wait(
            UL_COMPARE_AND_WAIT_SHARED,
            word.as_ptr().cast(),
            u64::from(expected),
            us,
        );
    }
}

/// Wakes every process waiting on `word` (any process mapping it).
#[allow(unsafe_code)]
pub fn wake_all(word: &AtomicU32) {
    // SAFETY: FFI boundary; the address is only used as a wait-queue key.
    unsafe {
        __ulock_wake(
            UL_COMPARE_AND_WAIT_SHARED | ULF_WAKE_ALL,
            word.as_ptr().cast(),
            0,
        );
    }
}
