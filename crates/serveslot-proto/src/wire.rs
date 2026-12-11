//! Messages over the plugin's control channel, with optional fds.
//!
//! Unix: a Unix socket, fds as `SCM_RIGHTS`. Linux keeps message
//! boundaries (`SOCK_SEQPACKET`); on a stream socket (macOS) a message is
//! read by its 4-byte length prefix, and its fds arrive with its first
//! bytes.
//!
//! Windows (D-034): a byte-mode named pipe. Each message is followed by
//! one byte, the number of handles `n`, and `n` little-endian u64 handle
//! values; the sender has already duplicated each handle into the
//! receiving process (`platform::set_peer`).

use std::io;
#[cfg(unix)]
use std::io::{IoSlice, IoSliceMut};
#[cfg(unix)]
use std::mem::MaybeUninit;

#[cfg(unix)]
use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, ReturnFlags, SendAncillaryBuffer,
    SendAncillaryMessage,
};

use crate::msg::{Msg, MAX_FRAME};
use crate::os::{AsFd, BorrowedFd, OwnedFd};

/// Most fds carried by one message: ring, signal page, two Windows events
/// and the cursor pages of a lossless topic.
pub const MAX_FDS: usize = 4 + crate::layout::MAX_CURSORS;

/// Creates a connected control socket pair (both ends close-on-exec).
pub fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    crate::platform::control_pair()
}

/// Sends one message with `fds` attached.
#[cfg(unix)]
pub fn send(sock: impl AsFd, msg: &Msg, fds: &[BorrowedFd<'_>]) -> io::Result<()> {
    let bytes = msg.encode();
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !fds.is_empty() && !control.push(SendAncillaryMessage::ScmRights(fds)) {
        return Err(io::Error::other("too many fds"));
    }
    let n = loop {
        match rustix::net::sendmsg(
            &sock,
            &[IoSlice::new(&bytes)],
            &mut control,
            crate::platform::SEND_FLAGS,
        ) {
            Err(rustix::io::Errno::INTR) => continue,
            r => break r?,
        }
    };
    if n == bytes.len() {
        return Ok(());
    }
    if !crate::platform::STREAM {
        return Err(io::Error::other("short send"));
    }
    // A stream may take the message in pieces; the fds went with the first.
    let mut rest = &bytes[n..];
    while !rest.is_empty() {
        match rustix::net::send(&sock, rest, crate::platform::SEND_FLAGS) {
            Err(rustix::io::Errno::INTR) => continue,
            Ok(0) => return Err(io::Error::other("short send")),
            Ok(k) => rest = &rest[k..],
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// One `recvmsg` into `buf`; fds are appended to `fds`. Returns the byte
/// count (0: peer closed) and whether anything was truncated.
#[cfg(unix)]
fn recv_part(
    sock: BorrowedFd<'_>,
    buf: &mut [u8],
    fds: &mut Vec<OwnedFd>,
) -> io::Result<(usize, bool)> {
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let r = loop {
        match rustix::net::recvmsg(
            sock,
            &mut [IoSliceMut::new(buf)],
            &mut control,
            crate::platform::RECV_FLAGS,
        ) {
            Err(rustix::io::Errno::INTR) => continue,
            r => break r?,
        }
    };
    for m in control.drain() {
        if let RecvAncillaryMessage::ScmRights(it) = m {
            for fd in it {
                crate::platform::set_cloexec(&fd)?;
                fds.push(fd);
            }
        }
    }
    let trunc = r.flags.contains(ReturnFlags::TRUNC) || r.flags.contains(ReturnFlags::CTRUNC);
    Ok((r.bytes, trunc))
}

/// Fills `buf` from a stream; `Ok(false)` if the peer closed before the
/// first byte.
#[cfg(unix)]
fn recv_exact(sock: BorrowedFd<'_>, buf: &mut [u8], fds: &mut Vec<OwnedFd>) -> io::Result<bool> {
    let mut got = 0;
    while got < buf.len() {
        let (n, trunc) = recv_part(sock, &mut buf[got..], fds)?;
        if trunc {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "control data truncated",
            ));
        }
        if n == 0 {
            if got == 0 {
                return Ok(false);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "message cut short",
            ));
        }
        got += n;
        // Each fragment can carry fds: cap the message's total, so a peer
        // dribbling bytes cannot pile up fds in the receiver (faz-8/06b).
        if fds.len() > MAX_FDS {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "too many fds"));
        }
    }
    Ok(true)
}

#[cfg(unix)]
fn recv_stream(sock: BorrowedFd<'_>) -> io::Result<Option<(Msg, Vec<OwnedFd>)>> {
    let mut buf = [0u8; MAX_FRAME];
    let mut fds = Vec::new();
    if !recv_exact(sock, &mut buf[..4], &mut fds)? {
        return Ok(None);
    }
    let len = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
    if len > MAX_FRAME - 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too long",
        ));
    }
    if !recv_exact(sock, &mut buf[4..4 + len], &mut fds)? && len > 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "message cut short",
        ));
    }
    let msg =
        Msg::decode(&buf[..4 + len]).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some((msg, fds)))
}

/// Receives one message and its fds. `Ok(None)` when the peer closed.
#[cfg(unix)]
pub fn recv(sock: impl AsFd) -> io::Result<Option<(Msg, Vec<OwnedFd>)>> {
    if crate::platform::STREAM {
        return recv_stream(sock.as_fd());
    }
    let mut buf = [0u8; MAX_FRAME];
    let mut fds = Vec::new();
    let (n, trunc) = recv_part(sock.as_fd(), &mut buf, &mut fds)?;
    if n == 0 {
        return Ok(None);
    }
    if trunc {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message truncated",
        ));
    }
    let msg = Msg::decode(&buf[..n]).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some((msg, fds)))
}

/// The pipe end as a `File` that is never closed by us.
#[cfg(windows)]
#[allow(unsafe_code)]
fn pipe_file(sock: BorrowedFd<'_>) -> std::mem::ManuallyDrop<std::fs::File> {
    use std::os::windows::io::{AsRawHandle, FromRawHandle};
    // SAFETY: FFI boundary; the handle stays owned by the caller (the File
    // is never dropped) and lives for this call.
    std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_handle(sock.as_raw_handle()) })
}

/// Sends one message with `fds` attached (duplicated into the peer first).
#[cfg(windows)]
pub fn send(sock: impl AsFd, msg: &Msg, fds: &[BorrowedFd<'_>]) -> io::Result<()> {
    use std::io::Write;
    if fds.len() > MAX_FDS {
        return Err(io::Error::other("too many fds"));
    }
    let sock = sock.as_fd();
    let mut bytes = msg.encode();
    bytes.push(fds.len() as u8);
    for fd in fds {
        let v = crate::platform::duplicate_for(sock, *fd)?;
        bytes.extend_from_slice(&v.to_le_bytes());
    }
    let mut f = pipe_file(sock);
    f.write_all(&bytes)
}

/// Fills `buf`; `Ok(false)` if the peer closed before the first byte.
#[cfg(windows)]
fn read_exact(f: &mut std::fs::File, buf: &mut [u8]) -> io::Result<bool> {
    use std::io::Read;
    let mut got = 0;
    while got < buf.len() {
        match f.read(&mut buf[got..]) {
            Ok(0) if got == 0 => return Ok(false),
            Ok(0) => {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "message cut short",
                ))
            }
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(true)
}

/// Receives one message and its handles. `Ok(None)` when the peer closed.
#[cfg(windows)]
pub fn recv(sock: impl AsFd) -> io::Result<Option<(Msg, Vec<OwnedFd>)>> {
    recv_windows(sock.as_fd(), true)
}

/// Reads one message; with `take`, its handle values become handles of
/// this process (the sender duplicated them here), else any handle value
/// is refused without being touched.
#[cfg(windows)]
fn recv_windows(sock: BorrowedFd<'_>, take: bool) -> io::Result<Option<(Msg, Vec<OwnedFd>)>> {
    let cut = || io::Error::new(io::ErrorKind::UnexpectedEof, "message cut short");
    let mut f = pipe_file(sock);
    let mut buf = [0u8; MAX_FRAME];
    if !read_exact(&mut f, &mut buf[..4])? {
        return Ok(None);
    }
    let len = u32::from_le_bytes(buf[..4].try_into().unwrap()) as usize;
    if len > MAX_FRAME - 4 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too long",
        ));
    }
    let mut count = [0u8; 1];
    if !read_exact(&mut f, &mut buf[4..4 + len])? && len > 0 || !read_exact(&mut f, &mut count)? {
        return Err(cut());
    }
    if usize::from(count[0]) > MAX_FDS || (!take && count[0] > 0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unexpected handles",
        ));
    }
    let mut fds = Vec::with_capacity(count[0].into());
    for _ in 0..count[0] {
        let mut v = [0u8; 8];
        if !read_exact(&mut f, &mut v)? {
            return Err(cut());
        }
        fds.push(crate::platform::received_handle(u64::from_le_bytes(v))?);
    }
    let msg =
        Msg::decode(&buf[..4 + len]).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some((msg, fds)))
}

/// Receives one message from a peer that must send no fds or handles: the
/// runtime reading a plugin (faz-8/06b). Any attached fd is closed and the
/// message refused; on Windows a handle value is never taken as one of
/// this process's handles (a plugin could otherwise name, and close, any
/// handle of the runtime).
pub fn recv_plain(sock: impl AsFd) -> io::Result<Option<Msg>> {
    #[cfg(windows)]
    let got = recv_windows(sock.as_fd(), false)?;
    #[cfg(unix)]
    let got = recv(sock)?;
    match got {
        None => Ok(None),
        Some((_, fds)) if !fds.is_empty() => {
            Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected fds"))
        }
        Some((m, _)) => Ok(Some(m)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::msg::Kind;

    #[test]
    fn message_and_fds_roundtrip() {
        let (a, b) = pair().unwrap();
        let (x, _y) = pair().unwrap();
        let m = Msg::Open {
            kind: Kind::Publish,
            topic: "t".into(),
        };
        send(&a, &m, &[x.as_fd()]).unwrap();
        let (got, fds) = recv(&b).unwrap().unwrap();
        assert_eq!(got, m);
        assert_eq!(fds.len(), 1);
        drop(a);
        assert!(recv(&b).unwrap().is_none());
    }

    #[test]
    fn plain_receiver_refuses_fds() {
        let (a, b) = pair().unwrap();
        let (x, _y) = pair().unwrap();
        let m = Msg::Hello { version: 5 };
        send(&a, &m, &[]).unwrap();
        assert_eq!(recv_plain(&b).unwrap(), Some(m.clone()));
        send(&a, &m, &[x.as_fd()]).unwrap();
        let e = recv_plain(&b).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidData, "{e}");
    }
}
