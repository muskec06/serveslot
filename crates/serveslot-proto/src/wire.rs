//! Messages over a `SOCK_SEQPACKET` Unix socket, with optional fds
//! (`SCM_RIGHTS`).

use std::io;
use std::io::{IoSlice, IoSliceMut};
use std::mem::MaybeUninit;
use std::os::fd::{AsFd, BorrowedFd, OwnedFd};

use rustix::net::{
    RecvAncillaryBuffer, RecvAncillaryMessage, RecvFlags, ReturnFlags, SendAncillaryBuffer,
    SendAncillaryMessage, SendFlags,
};

use crate::msg::{Msg, MAX_FRAME};

/// Most fds carried by one message.
pub const MAX_FDS: usize = 4;

/// Creates a connected control socket pair (both ends close-on-exec).
pub fn pair() -> io::Result<(OwnedFd, OwnedFd)> {
    Ok(rustix::net::socketpair(
        rustix::net::AddressFamily::UNIX,
        rustix::net::SocketType::SEQPACKET,
        rustix::net::SocketFlags::CLOEXEC,
        None,
    )?)
}

/// Sends one message with `fds` attached.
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
            SendFlags::NOSIGNAL,
        ) {
            Err(rustix::io::Errno::INTR) => continue,
            r => break r?,
        }
    };
    if n != bytes.len() {
        return Err(io::Error::other("short send"));
    }
    Ok(())
}

/// Receives one message and its fds. `Ok(None)` when the peer closed.
pub fn recv(sock: impl AsFd) -> io::Result<Option<(Msg, Vec<OwnedFd>)>> {
    let mut buf = [0u8; MAX_FRAME];
    let mut space = [MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(MAX_FDS))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let r = loop {
        match rustix::net::recvmsg(
            &sock,
            &mut [IoSliceMut::new(&mut buf)],
            &mut control,
            RecvFlags::CMSG_CLOEXEC,
        ) {
            Err(rustix::io::Errno::INTR) => continue,
            r => break r?,
        }
    };
    let mut fds = Vec::new();
    for m in control.drain() {
        if let RecvAncillaryMessage::ScmRights(it) = m {
            fds.extend(it);
        }
    }
    if r.bytes == 0 {
        return Ok(None);
    }
    if r.flags.contains(ReturnFlags::TRUNC) || r.flags.contains(ReturnFlags::CTRUNC) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message truncated",
        ));
    }
    let msg =
        Msg::decode(&buf[..r.bytes]).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    Ok(Some((msg, fds)))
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
}
