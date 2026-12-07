//! Small OS helpers: clock, CPU usage, futex/ulock waits, inherited fds,
//! socket pairs and pipes (Linux and macOS; Windows in `sys/win.rs`).

use std::io;
#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use serveslot_proto::os::OwnedFd;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;

/// CPU cycles this process used (Windows: QueryProcessCycleTime, exact
/// where CPU times come in 15.6 ms ticks); none on Unix.
#[cfg(unix)]
pub fn cycles() -> Option<u64> {
    None
}

#[cfg(unix)]
/// CLOCK_MONOTONIC in ns (system-wide: comparable across processes).
pub fn now_ns() -> u64 {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Monotonic);
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

/// CPU time and peak RSS of this process.
#[derive(Debug, Clone, Copy, Default)]
pub struct Usage {
    pub user_s: f64,
    pub sys_s: f64,
    pub maxrss_kb: u64,
}

impl Usage {
    pub fn cpu_s(&self) -> f64 {
        self.user_s + self.sys_s
    }

    pub fn since(&self, start: &Usage) -> Usage {
        Usage {
            user_s: self.user_s - start.user_s,
            sys_s: self.sys_s - start.sys_s,
            maxrss_kb: self.maxrss_kb,
        }
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
pub fn usage() -> Usage {
    let mut ru = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: FFI boundary. getrusage writes a full `rusage` into the pointer
    // we pass; the buffer is zero-initialised and lives on our stack.
    let ru = unsafe {
        libc::getrusage(libc::RUSAGE_SELF, ru.as_mut_ptr());
        ru.assume_init()
    };
    let tv = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    Usage {
        user_s: tv(ru.ru_utime),
        sys_s: tv(ru.ru_stime),
        // Linux reports kilobytes, macOS bytes.
        maxrss_kb: if cfg!(target_os = "macos") {
            ru.ru_maxrss as u64 / 1024
        } else {
            ru.ru_maxrss as u64
        },
    }
}

/// Waits while `word == val` (at most `timeout`).
pub fn wait(word: &AtomicU32, val: u32, timeout: Duration) {
    serveslot_proto::platform::wait(word, val, Some(timeout));
}

pub fn wake(word: &AtomicU32) {
    serveslot_proto::platform::wake_all(word);
}

#[cfg(unix)]
fn cloexec(fd: &OwnedFd) -> io::Result<()> {
    let flags = rustix::io::fcntl_getfd(fd)?;
    rustix::io::fcntl_setfd(fd, flags | rustix::io::FdFlags::CLOEXEC)?;
    Ok(())
}

/// Environment variable: send/receive buffer size in bytes for every
/// benchmark socket pair (default: the system's). Recorded in the results.
pub const SOCKBUF_ENV: &str = "SERVESLOT_BENCH_SOCKBUF";

/// The requested socket buffer size, if any.
pub fn sockbuf() -> Option<usize> {
    std::env::var(SOCKBUF_ENV).ok()?.parse().ok()
}

#[cfg(unix)]
/// A close-on-exec Unix socket pair of type `ty` (buffers from
/// [`SOCKBUF_ENV`] when set).
pub fn socket_pair(ty: rustix::net::SocketType) -> io::Result<(OwnedFd, OwnedFd)> {
    use rustix::net::{sockopt, AddressFamily, SocketFlags};
    let (a, b) = rustix::net::socketpair(AddressFamily::UNIX, ty, SocketFlags::empty(), None)?;
    cloexec(&a)?;
    cloexec(&b)?;
    if let Some(n) = sockbuf() {
        for fd in [&a, &b] {
            sockopt::set_socket_send_buffer_size(fd, n)?;
            sockopt::set_socket_recv_buffer_size(fd, n)?;
        }
    }
    Ok((a, b))
}

#[cfg(unix)]
/// A close-on-exec pipe (read end, write end).
pub fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let (r, w) = rustix::pipe::pipe()?;
    cloexec(&r)?;
    cloexec(&w)?;
    Ok((r, w))
}

/// Blocks until `cond()` is true, sleeping on `word` with `flag` raised so the
/// other side knows to wake us. `cond` must read `word` (SeqCst).
pub fn block_until(word: &AtomicU32, flag: &AtomicU32, mut cond: impl FnMut() -> bool) {
    while !cond() {
        let seen = word.load(Ordering::SeqCst);
        flag.store(1, Ordering::SeqCst);
        if !cond() {
            wait(word, seen, Duration::from_millis(100));
        }
        flag.store(0, Ordering::SeqCst);
    }
}

/// Publishes a new value of `word` and wakes the other side if it sleeps.
pub fn publish(word: &AtomicU32, flag: &AtomicU32, val: u32) {
    word.store(val, Ordering::SeqCst);
    if flag.load(Ordering::SeqCst) != 0 {
        wake(word);
    }
}

#[cfg(unix)]
/// An fd created without CLOEXEC so the child process inherits it.
pub fn inheritable(fd: OwnedFd) -> io::Result<OwnedFd> {
    rustix::io::fcntl_setfd(&fd, rustix::io::FdFlags::empty())?;
    Ok(fd)
}

#[cfg(unix)]
pub fn raw(fd: &OwnedFd) -> String {
    fd.as_raw_fd().to_string()
}

#[cfg(unix)]
/// A child process of the benchmark: die with the parent, so a failed
/// consumer never leaves its producer blocked on credit forever.
pub fn die_with_parent() {
    // Linux only; on macOS the parent kills its children when it finishes.
    #[cfg(target_os = "linux")]
    let _ = rustix::process::set_parent_process_death_signal(Some(rustix::process::Signal::KILL));
}

/// Takes ownership of an fd number passed on the command line.
pub fn take(arg: &str) -> io::Result<OwnedFd> {
    let n = arg
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "bad fd number"))?;
    serveslot_sdk::map::inherited_fd(n)
}

/// A producer process the consumer started: ends with the consumer
/// (Windows: a kill-on-close job; on Unix the child arranges it itself,
/// `die_with_parent`).
#[cfg(unix)]
pub fn bind_child(_child: &std::process::Child) {}
