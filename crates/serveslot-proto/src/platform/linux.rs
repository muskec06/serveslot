//! Linux: `SOCK_SEQPACKET` socket pairs, sealed memfds and futexes.

use std::io;
use std::os::fd::OwnedFd;
use std::sync::atomic::AtomicU32;
use std::time::Duration;

use rustix::fs::{MemfdFlags, SealFlags};
use rustix::net::{RecvFlags, SendFlags};
use rustix::thread::futex;

/// The control socket keeps message boundaries (`SOCK_SEQPACKET`).
pub const STREAM: bool = false;

/// Received fds are already close-on-exec ([`RECV_FLAGS`]).
pub fn set_cloexec(_fd: impl std::os::fd::AsFd) -> io::Result<()> {
    Ok(())
}

/// Flags for every `sendmsg` on a control socket: no `SIGPIPE` when the
/// peer is gone (the call fails with `EPIPE` instead).
pub const SEND_FLAGS: SendFlags = SendFlags::NOSIGNAL;

/// Flags for every `recvmsg` on a control socket: received fds are
/// close-on-exec from the start.
pub const RECV_FLAGS: RecvFlags = RecvFlags::CMSG_CLOEXEC;

/// A connected pair of control sockets that keep message boundaries; both
/// ends close-on-exec.
pub fn control_pair() -> io::Result<(OwnedFd, OwnedFd)> {
    Ok(rustix::net::socketpair(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::SEQPACKET,
        rustix::net::SocketFlags::CLOEXEC,
        None,
    )?)
}

/// An anonymous shared memory object of `len` bytes, close-on-exec. With
/// `fixed`, its size is sealed: nobody can shrink it under a mapping
/// (SIGBUS) or grow it.
pub fn shared_memory(name: &str, len: u64, fixed: bool) -> io::Result<OwnedFd> {
    let flags = if fixed {
        MemfdFlags::CLOEXEC | MemfdFlags::ALLOW_SEALING
    } else {
        MemfdFlags::CLOEXEC
    };
    let fd = rustix::fs::memfd_create(format!("serveslot:{name}"), flags)?;
    rustix::fs::ftruncate(&fd, len)?;
    if fixed {
        rustix::fs::fcntl_add_seals(&fd, SealFlags::SHRINK | SealFlags::GROW | SealFlags::SEAL)?;
    }
    Ok(fd)
}

/// [`shared_memory`] (fixed size) plus a read-only descriptor of the same
/// object, opened through `/proc/self/fd`.
///
/// The object's mode is then set to 0 (faz-8/06b): a memfd is created
/// 0777, so whoever holds the read-only descriptor could otherwise open
/// `/proc/self/fd/N` again for writing. With mode 0 only a process with
/// CAP_DAC_OVERRIDE or the owner (who may chmod it back) can; plugins of
/// a root runtime run as another uid, and same-uid plugins are kept from
/// chmod by seccomp.
pub fn shared_memory_ro(name: &str, len: u64) -> io::Result<(OwnedFd, OwnedFd)> {
    let fd = shared_memory(name, len, true)?;
    let ro = rustix::fs::open(
        format!("/proc/self/fd/{}", std::os::fd::AsRawFd::as_raw_fd(&fd)),
        rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )?;
    rustix::fs::fchmod(&fd, rustix::fs::Mode::empty())?;
    Ok((fd, ro))
}

/// Blocks while `word` holds `expected`, at most `timeout` (no limit with
/// `None`). Spurious wake-ups are possible: callers re-check their state.
#[inline]
pub fn wait(word: &AtomicU32, expected: u32, timeout: Option<Duration>) {
    let ts = timeout.map(|t| rustix::time::Timespec {
        tv_sec: t.as_secs() as i64,
        tv_nsec: i64::from(t.subsec_nanos()),
    });
    let _ = futex::wait(word, futex::Flags::empty(), expected, ts.as_ref());
}

/// Wakes every process waiting on `word` (any process mapping it).
#[inline]
pub fn wake_all(word: &AtomicU32) {
    let _ = futex::wake(word, futex::Flags::empty(), i32::MAX as u32);
}
