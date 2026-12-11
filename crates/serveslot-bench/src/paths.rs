//! Transports under test. Each moves fixed-size records from a producer
//! process to a consumer process, losslessly.
//!
//! Record: `seq: u64 | stamp_ns: u64 | body`, body bytes = `seq as u8`.
//! The producer fills the whole record for every send; the consumer reads
//! every byte (checksum). That work is the same on every path.

use std::fs::File;
use std::io::{self, Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[cfg(unix)]
use rustix::net::{RecvFlags, SendFlags, SocketType};
use serveslot_proto::layout;
use serveslot_proto::os::OwnedFd;
use serveslot_sdk::map::Mapping;
use serveslot_sdk::{Publisher, Subscriber, TopicInfo};

use crate::sys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// Unix stream socketpair, read_exact/write_all.
    #[cfg_attr(windows, allow(dead_code))]
    UnixStream,
    /// Unix seqpacket socketpair, one message per record.
    #[cfg_attr(windows, allow(dead_code))]
    UnixSeqpacket,
    /// Anonymous pipe (default 64 KiB buffer).
    Pipe,
    /// Core ring: producer fills a private buffer, `Publisher::send`
    /// copies it in; subscriber copies out (2 copies). Credit flow control.
    RingCopy,
    /// Core ring: producer fills the slot in place (`send_with`);
    /// subscriber copies out (`recv`, 1 copy). The best today's SDK offers.
    Ring,
    /// Same memfd ring idea, but the consumer reads the slot in place
    /// (0 copies). Not in the SDK: the upper bound a zero-copy read API
    /// would give.
    #[cfg_attr(windows, allow(dead_code))]
    ShmInplace,
    /// SDK, lossless topic (E-2): the producer fills the
    /// slot in place (`send_with`) and waits for the consumer through the
    /// ring's own cursors; the consumer reads in place (`recv_with`, 0
    /// copies). No bench-side credit.
    RingLossless,
    /// gRPC, one unary call per record (go-plugin's usual call).
    GrpcUnary,
    /// gRPC client-streaming call (best case for gRPC).
    GrpcStream,
    /// Windows: TCP loopback, TCP_NODELAY, read_exact/write_all.
    #[cfg_attr(unix, allow(dead_code))]
    Tcp,
    /// Windows: AF_UNIX stream socket (Winsock), read_exact/write_all.
    #[cfg_attr(unix, allow(dead_code))]
    AfUnix,
}

impl Path {
    /// macOS has no SOCK_SEQPACKET for Unix sockets; Windows has no
    /// socketpair, seqpacket or memfd-style in-place experiment.
    pub fn supported(self) -> bool {
        if cfg!(windows) {
            return !matches!(
                self,
                Path::UnixStream | Path::UnixSeqpacket | Path::ShmInplace
            );
        }
        !(cfg!(target_os = "macos") && self == Path::UnixSeqpacket)
            && !matches!(self, Path::Tcp | Path::AfUnix)
    }

    /// The producer connects to an address instead of inheriting handles.
    pub fn addressed(self) -> bool {
        cfg!(windows)
            && matches!(
                self,
                Path::Tcp | Path::AfUnix | Path::GrpcUnary | Path::GrpcStream
            )
    }
}

#[cfg(unix)]
pub const ALL: [Path; 7] = [
    Path::UnixStream,
    Path::UnixSeqpacket,
    Path::Pipe,
    Path::RingCopy,
    Path::Ring,
    Path::ShmInplace,
    Path::RingLossless,
];

/// Windows (faz-3/07a): Winsock AF_UNIX, TCP loopback and a named pipe
/// against the rings.
#[cfg(windows)]
pub const ALL: [Path; 6] = [
    Path::AfUnix,
    Path::Tcp,
    Path::Pipe,
    Path::RingCopy,
    Path::Ring,
    Path::RingLossless,
];

/// Competitor paths (faz-0/03a): run with `--paths`.
pub const GRPC: [Path; 2] = [Path::GrpcUnary, Path::GrpcStream];

impl Path {
    pub fn name(self) -> &'static str {
        match self {
            Path::UnixStream => "unix-stream",
            Path::UnixSeqpacket => "unix-seqpacket",
            Path::Pipe if cfg!(windows) => "named-pipe",
            Path::Pipe => "pipe",
            Path::RingCopy => "ring-copy",
            Path::Ring => "ring",
            Path::ShmInplace => "shm-inplace",
            Path::RingLossless => "ring-lossless",
            Path::GrpcUnary => "grpc-unary",
            Path::GrpcStream => "grpc-stream",
            Path::Tcp => "tcp-loopback",
            Path::AfUnix => "afunix-stream",
        }
    }

    pub fn from_name(s: &str) -> Option<Path> {
        ALL.into_iter().chain(GRPC).find(|p| p.name() == s)
    }

    /// Copies of the record body between producer fill and consumer read.
    pub fn copies(self) -> &'static str {
        match self {
            Path::UnixStream | Path::UnixSeqpacket | Path::Pipe | Path::Tcp | Path::AfUnix => {
                "2 (user->kernel->user)"
            }
            Path::RingCopy => "2 (buf->shm->buf)",
            Path::Ring => "1 (shm->buf)",
            Path::ShmInplace | Path::RingLossless => "0",
            Path::GrpcUnary | Path::GrpcStream => {
                ">=4 (buf->message, encode->frame, user->kernel->user, decode)"
            }
        }
    }
}

/// Fills a record in place and stamps it last.
pub fn fill(buf: &mut [u8], seq: u64) {
    buf.fill(seq as u8);
    buf[..8].copy_from_slice(&seq.to_le_bytes());
    buf[8..16].copy_from_slice(&sys::now_ns().to_le_bytes());
}

/// What the consumer learns from one record.
pub struct Seen {
    pub seq: u64,
    pub stamp: u64,
    pub ok: bool,
    pub sum: u64,
}

/// Reads every byte of the record (u64 sum) and checks it.
pub fn inspect(buf: &[u8]) -> Seen {
    let seq = u64::from_le_bytes(buf[..8].try_into().unwrap());
    let stamp = u64::from_le_bytes(buf[8..16].try_into().unwrap());
    let sum = buf.chunks_exact(8).fold(0u64, |a, c| {
        a.wrapping_add(u64::from_le_bytes(c.try_into().unwrap()))
    });
    let ok =
        buf[16..].iter().step_by(4093).all(|&b| b == seq as u8) && buf.last() == Some(&(seq as u8));
    Seen {
        seq,
        stamp,
        ok,
        sum,
    }
}

// Control page shared by the memfd paths (u32 words).
const CTL_ACK: usize = 0; // records consumed (mod 2^32)
const CTL_PWAIT: usize = 4; // producer sleeps on ACK
#[cfg(unix)]
const CTL_WSEQ: usize = 8; // records published (shm-inplace only)
#[cfg(unix)]
const CTL_CWAIT: usize = 12; // consumer sleeps on WSEQ
const CTL_LEN: u64 = 4096;

/// Shared memory of `len` bytes (Linux memfd, macOS POSIX shm).
pub fn memfd(name: &str, len: u64) -> io::Result<OwnedFd> {
    serveslot_proto::platform::shared_memory(name, len, false)
}

/// Ring parameters as the runtime would choose them.
pub fn topic_info(size: usize) -> TopicInfo {
    let record_size = size as u32;
    let capacity = layout::default_capacity(record_size);
    TopicInfo {
        record_size,
        capacity,
        ring_len: layout::ring_len(record_size, capacity) as u64,
        signal_len: layout::SIGNAL_LEN as u64,
        ..TopicInfo::default()
    }
}

/// A lossless topic with one cursor slot; the consumer holds cursor 0.
pub fn lossless_info(size: usize) -> TopicInfo {
    TopicInfo {
        lossless: true,
        signal_len: layout::SIGNAL_LEN_LOSSLESS as u64,
        ..topic_info(size)
    }
}

/// Created by the consumer; `child_fds` go to the producer (inherited).
/// Windows socket paths: the consumer listens (`listener`) and the
/// producer connects to `addr` instead.
pub struct Setup {
    pub mine: Vec<OwnedFd>,
    pub child_fds: Vec<OwnedFd>,
    pub addr: Option<String>,
    #[cfg(windows)]
    pub listener: Option<Listener>,
}

impl Setup {
    /// The consumer end: opens the handles, or (Windows socket paths)
    /// listens; the setup keeps what goes to the producer.
    pub fn consumer(&mut self, path: Path, size: usize) -> io::Result<Consumer> {
        #[cfg(windows)]
        if let Some(l) = self.listener.take() {
            return Ok(Consumer::listening(path, size, l));
        }
        Consumer::open(path, size, std::mem::take(&mut self.mine))
    }

    /// Arguments that hand the producer end to a child: the address, then
    /// the inherited handle values.
    pub fn child_args(&self) -> Vec<String> {
        self.addr
            .iter()
            .cloned()
            .chain(self.child_fds.iter().map(sys::raw))
            .collect()
    }
}

/// The producer end from a child's arguments (`Setup::child_args`).
pub fn producer(path: Path, size: usize, args: &[String]) -> io::Result<Producer> {
    if path.addressed() {
        let addr = args.first().ok_or_else(|| io::Error::other("no address"))?;
        #[cfg(windows)]
        return Producer::connect(path, size, addr);
        #[cfg(unix)]
        return Err(io::Error::other(format!("no addressed paths here: {addr}")));
    }
    let fds = args
        .iter()
        .map(|f| sys::take(f))
        .collect::<io::Result<Vec<_>>>()?;
    Producer::open(path, size, fds)
}

/// Windows: what the consumer accepts the producer's connection on.
#[cfg(windows)]
pub enum Listener {
    Tcp(std::net::TcpListener),
    AfUnix(crate::afunix::UnixSock, std::path::PathBuf),
}

#[cfg(windows)]
fn tcp_bufs(s: &std::net::TcpStream) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    s.set_nodelay(true)?;
    sys::set_socket_buffers(s.as_raw_socket() as usize)
}

/// Windows paths: listeners, events with the rings.
#[cfg(windows)]
pub fn setup(path: Path, size: usize) -> io::Result<Setup> {
    use serveslot_proto::platform::event;
    let mut addr = None;
    let mut listener = None;
    let (mine, child) = match path {
        Path::Tcp | Path::GrpcUnary | Path::GrpcStream => {
            let l = std::net::TcpListener::bind("127.0.0.1:0")?;
            addr = Some(l.local_addr()?.to_string());
            listener = Some(Listener::Tcp(l));
            (vec![], vec![])
        }
        Path::AfUnix => {
            let p = crate::afunix::temp_path();
            let l = crate::afunix::UnixSock::listen(&p)?;
            addr = Some(p.display().to_string());
            listener = Some(Listener::AfUnix(l, p));
            (vec![], vec![])
        }
        Path::Pipe => {
            let (r, w) = sys::pipe()?;
            (vec![r], vec![w])
        }
        Path::RingCopy | Path::Ring => {
            let info = topic_info(size);
            let mine = vec![
                memfd("ring", info.ring_len)?,
                memfd("signal", info.signal_len)?,
                memfd("ctl", CTL_LEN)?,
                event()?,
                event()?,
                event()?,
            ];
            let child = mine
                .iter()
                .map(|h| h.try_clone())
                .collect::<io::Result<_>>()?;
            (mine, child)
        }
        Path::RingLossless => {
            let info = lossless_info(size);
            let sig = memfd("signal", info.signal_len)?;
            let page = memfd("cursor", layout::CURSOR_PAGE_LEN as u64)?;
            let mine = vec![memfd("ring", info.ring_len)?, sig, event()?, event()?, page];
            let child = mine
                .iter()
                .map(|h| h.try_clone())
                .collect::<io::Result<_>>()?;
            (mine, child)
        }
        _ => return Err(io::Error::new(io::ErrorKind::Unsupported, "not on Windows")),
    };
    let child_fds = child
        .into_iter()
        .map(sys::inheritable)
        .collect::<io::Result<_>>()?;
    Ok(Setup {
        mine,
        child_fds,
        addr,
        listener,
    })
}

/// Windows: registers the ctl page's ACK word with its event (both sides),
/// so credit waits sleep on the event instead of polling.
#[cfg(windows)]
fn ack_event(ctl: &Mapping, ev: OwnedFd) {
    serveslot_proto::platform::register_waker(ctl.u32_at(CTL_ACK), ev);
}

#[cfg(unix)]
pub fn setup(path: Path, size: usize) -> io::Result<Setup> {
    let pair = crate::sys::socket_pair;
    let (mine, child) = match path {
        Path::UnixStream | Path::GrpcUnary | Path::GrpcStream => {
            let (a, b) = pair(SocketType::STREAM)?;
            (vec![a], vec![b])
        }
        Path::UnixSeqpacket => {
            if !path.supported() {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "no SOCK_SEQPACKET here",
                ));
            }
            let (a, b) = pair(SocketType::SEQPACKET)?;
            (vec![a], vec![b])
        }
        Path::Pipe => {
            let (r, w) = crate::sys::pipe()?;
            (vec![r], vec![w])
        }
        Path::RingCopy | Path::Ring => {
            let info = topic_info(size);
            let ring = memfd("ring", info.ring_len)?;
            let sig = memfd("signal", info.signal_len)?;
            let ctl = memfd("ctl", CTL_LEN)?;
            let child = vec![ring.try_clone()?, sig.try_clone()?, ctl.try_clone()?];
            (vec![ring, sig, ctl], child)
        }
        Path::RingLossless => {
            let info = lossless_info(size);
            let ring = memfd("ring", info.ring_len)?;
            let sig = memfd("signal", info.signal_len)?;
            // One subscriber: the consumer, with its cursor page.
            let page = memfd("cursor", layout::CURSOR_PAGE_LEN as u64)?;
            let child = vec![ring.try_clone()?, sig.try_clone()?, page.try_clone()?];
            (vec![ring, sig, page], child)
        }
        Path::ShmInplace => {
            let cap = topic_info(size).capacity as u64;
            let ring = memfd("inplace", CTL_LEN + cap * size as u64)?;
            let child = vec![ring.try_clone()?];
            (vec![ring], child)
        }
        Path::Tcp | Path::AfUnix => {
            return Err(io::Error::new(io::ErrorKind::Unsupported, "Windows only"))
        }
    };
    let child_fds = child
        .into_iter()
        .map(sys::inheritable)
        .collect::<io::Result<_>>()?;
    Ok(Setup {
        mine,
        child_fds,
        addr: None,
    })
}

/// Producer side.
pub enum Producer {
    #[cfg(unix)]
    Stream(UnixStream, Vec<u8>),
    #[cfg(unix)]
    Seqpacket(OwnedFd, Vec<u8>),
    #[cfg(windows)]
    Tcp(std::net::TcpStream, Vec<u8>),
    #[cfg(windows)]
    AfUnix(crate::afunix::UnixSock, Vec<u8>),
    Pipe(File, Vec<u8>),
    Ring {
        p: Publisher,
        ctl: Mapping,
        cap: u64,
        buf: Option<Vec<u8>>,
    },
    #[cfg(unix)]
    Inplace {
        m: Mapping,
        cap: u64,
        size: usize,
    },
    Lossless(Publisher),
    Grpc(crate::grpc::GrpcClient, Vec<u8>),
}

/// Error kind a transport uses for "record too large for this path".
#[cfg(unix)]
pub fn unsupported(e: &io::Error) -> bool {
    e.raw_os_error() == Some(libc::EMSGSIZE) || e.raw_os_error() == Some(libc::ENOBUFS)
}

#[cfg(windows)]
pub fn unsupported(_e: &io::Error) -> bool {
    false
}

impl Producer {
    /// Windows socket paths: connects to the consumer's `addr`.
    #[cfg(windows)]
    pub fn connect(path: Path, size: usize, addr: &str) -> io::Result<Self> {
        let buf = vec![0u8; size];
        Ok(match path {
            Path::Tcp => {
                let s = std::net::TcpStream::connect(addr)?;
                tcp_bufs(&s)?;
                Producer::Tcp(s, buf)
            }
            Path::GrpcUnary | Path::GrpcStream => {
                let s = std::net::TcpStream::connect(addr)?;
                Producer::Grpc(
                    crate::grpc::GrpcClient::connect_tcp(s, path == Path::GrpcStream)?,
                    buf,
                )
            }
            Path::AfUnix => Producer::AfUnix(
                crate::afunix::UnixSock::connect(std::path::Path::new(addr))?,
                buf,
            ),
            _ => return Err(io::Error::other("path takes handles")),
        })
    }

    pub fn open(path: Path, size: usize, mut fds: Vec<OwnedFd>) -> io::Result<Self> {
        let buf = vec![0u8; size];
        Ok(match path {
            #[cfg(unix)]
            Path::UnixStream => Producer::Stream(UnixStream::from(fds.remove(0)), buf),
            #[cfg(unix)]
            Path::GrpcUnary | Path::GrpcStream => Producer::Grpc(
                crate::grpc::GrpcClient::connect(fds.remove(0), path == Path::GrpcStream)?,
                buf,
            ),
            #[cfg(unix)]
            Path::UnixSeqpacket => Producer::Seqpacket(fds.remove(0), buf),
            Path::Pipe => Producer::Pipe(File::from(fds.remove(0)), buf),
            #[cfg(windows)]
            Path::RingCopy | Path::Ring => {
                let info = topic_info(size);
                let ctl = Mapping::new(&fds[2], CTL_LEN as usize, true)?;
                let mut it = fds.into_iter();
                let (ring, sig, _ctl) = (it.next().unwrap(), it.next().unwrap(), it.next());
                let (notify, release) = (it.next().unwrap(), it.next().unwrap());
                ack_event(&ctl, it.next().unwrap());
                let p = Publisher::from_handles(ring, sig, [notify, release], info)?;
                Producer::Ring {
                    p,
                    ctl,
                    cap: info.capacity as u64,
                    buf: (path == Path::RingCopy).then_some(buf),
                }
            }
            #[cfg(windows)]
            Path::RingLossless => {
                let mut it = fds.into_iter();
                let (ring, sig) = (it.next().unwrap(), it.next().unwrap());
                let ev = [it.next().unwrap(), it.next().unwrap()];
                let mut fds = serveslot_sdk::TopicFds::new(ring, sig);
                fds.events = Some(ev);
                fds.cursors = it.collect();
                let mut p = Publisher::open(fds, lossless_info(size))?;
                p.set_send_timeout(Some(Duration::from_secs(5)));
                Producer::Lossless(p)
            }
            #[cfg(windows)]
            _ => return Err(io::Error::other("not on Windows")),
            #[cfg(unix)]
            Path::RingCopy | Path::Ring => {
                let info = topic_info(size);
                let ctl = Mapping::new(&fds[2], CTL_LEN as usize, true)?;
                let mut it = fds.into_iter();
                let p = Publisher::from_fds(it.next().unwrap(), it.next().unwrap(), info)?;
                Producer::Ring {
                    p,
                    ctl,
                    cap: info.capacity as u64,
                    buf: (path == Path::RingCopy).then_some(buf),
                }
            }
            #[cfg(unix)]
            Path::RingLossless => {
                let mut it = fds.into_iter();
                let mut fds = serveslot_sdk::TopicFds::new(it.next().unwrap(), it.next().unwrap());
                fds.cursors = it.collect();
                let mut p = Publisher::open(fds, lossless_info(size))?;
                p.set_send_timeout(Some(Duration::from_secs(5)));
                Producer::Lossless(p)
            }
            #[cfg(unix)]
            Path::Tcp | Path::AfUnix => return Err(io::Error::other("Windows only")),
            #[cfg(unix)]
            Path::ShmInplace => {
                let cap = topic_info(size).capacity as u64;
                let len = (CTL_LEN + cap * size as u64) as usize;
                Producer::Inplace {
                    m: Mapping::new(&fds[0], len, true)?,
                    cap,
                    size,
                }
            }
        })
    }

    /// Called once after the last send (flushes streaming transports).
    pub fn finish(&mut self) -> io::Result<()> {
        match self {
            Producer::Grpc(c, _) => c.finish(),
            _ => Ok(()),
        }
    }

    pub fn send(&mut self, seq: u64) -> io::Result<()> {
        self.send_with(seq, |b| fill(b, seq))
    }

    /// Sends record `seq`, written by `write` (the whole record, header
    /// included) straight into the transport's buffer: the slot itself on
    /// the ring paths, the private send buffer elsewhere.
    pub fn send_with(&mut self, seq: u64, write: impl FnOnce(&mut [u8])) -> io::Result<()> {
        match self {
            #[cfg(unix)]
            Producer::Stream(s, buf) => {
                write(buf);
                s.write_all(buf)
            }
            #[cfg(windows)]
            Producer::Tcp(s, buf) => {
                write(buf);
                s.write_all(buf)
            }
            #[cfg(windows)]
            Producer::AfUnix(s, buf) => {
                write(buf);
                s.write_all(buf)
            }
            Producer::Pipe(f, buf) => {
                write(buf);
                f.write_all(buf)
            }
            Producer::Grpc(c, buf) => {
                write(buf);
                c.send(buf)
            }
            #[cfg(unix)]
            Producer::Seqpacket(fd, buf) => {
                write(buf);
                let n = rustix::net::send(&*fd, buf, SendFlags::empty())?;
                if n != buf.len() {
                    return Err(io::Error::other("short seqpacket send"));
                }
                Ok(())
            }
            Producer::Ring { p, ctl, cap, buf } => {
                // Credit: slot `seq` overwrites `seq - cap`; wait until it is consumed.
                let (ack, pwait) = (ctl.u32_at(CTL_ACK), ctl.u32_at(CTL_PWAIT));
                let cap = *cap;
                sys::block_until(ack, pwait, || {
                    (seq as u32).wrapping_sub(ack.load(Ordering::SeqCst)) < cap as u32
                });
                match buf {
                    Some(b) => {
                        write(b);
                        p.send(b)?;
                    }
                    None => {
                        p.send_with(p.record_size(), write)?;
                    }
                }
                Ok(())
            }
            Producer::Lossless(p) => {
                p.send_with(p.record_size(), write)?;
                Ok(())
            }
            #[cfg(unix)]
            Producer::Inplace { m, cap, size } => {
                let (ack, pwait) = (m.u32_at(CTL_ACK), m.u32_at(CTL_PWAIT));
                let cap = *cap;
                sys::block_until(ack, pwait, || {
                    (seq as u32).wrapping_sub(ack.load(Ordering::SeqCst)) < cap as u32
                });
                let off = CTL_LEN as usize + (seq % cap) as usize * *size;
                m.write_with(off, *size, write);
                sys::publish(m.u32_at(CTL_WSEQ), m.u32_at(CTL_CWAIT), seq as u32 + 1);
                Ok(())
            }
        }
    }
}

/// Consumer side.
pub enum Consumer {
    #[cfg(unix)]
    Stream(UnixStream, Vec<u8>),
    #[cfg(unix)]
    Seqpacket(OwnedFd, Vec<u8>),
    /// Windows socket paths before the producer connected.
    #[cfg(windows)]
    Pending(Option<Listener>, Path, usize),
    #[cfg(windows)]
    Tcp(std::net::TcpStream, Vec<u8>),
    #[cfg(windows)]
    AfUnix(crate::afunix::UnixSock, Vec<u8>),
    Pipe(File, Vec<u8>),
    Ring {
        s: Subscriber,
        ctl: Mapping,
        buf: Vec<u8>,
        next: u64,
    },
    #[cfg(unix)]
    Inplace {
        m: Mapping,
        cap: u64,
        size: usize,
        next: u64,
    },
    Lossless(Subscriber),
    Grpc(crate::grpc::GrpcServer, usize),
}

impl Consumer {
    /// Windows socket paths: accepts the producer at the first `recv`.
    #[cfg(windows)]
    pub fn listening(path: Path, size: usize, l: Listener) -> Self {
        Consumer::Pending(Some(l), path, size)
    }

    #[cfg(windows)]
    fn accept(l: Listener, path: Path, size: usize) -> io::Result<Self> {
        let buf = vec![0u8; size];
        Ok(match l {
            Listener::Tcp(l) => {
                let (s, _) = l.accept()?;
                if path == Path::Tcp {
                    tcp_bufs(&s)?;
                    Consumer::Tcp(s, buf)
                } else {
                    Consumer::Grpc(crate::grpc::GrpcServer::start_tcp(s)?, size)
                }
            }
            Listener::AfUnix(l, p) => {
                let s = l.accept()?;
                let _ = std::fs::remove_file(p);
                Consumer::AfUnix(s, buf)
            }
        })
    }

    pub fn open(path: Path, size: usize, mut fds: Vec<OwnedFd>) -> io::Result<Self> {
        let buf = vec![0u8; size];
        Ok(match path {
            #[cfg(unix)]
            Path::UnixStream => Consumer::Stream(UnixStream::from(fds.remove(0)), buf),
            #[cfg(unix)]
            Path::GrpcUnary | Path::GrpcStream => {
                Consumer::Grpc(crate::grpc::GrpcServer::start(fds.remove(0))?, size)
            }
            #[cfg(unix)]
            Path::UnixSeqpacket => Consumer::Seqpacket(fds.remove(0), buf),
            Path::Pipe => Consumer::Pipe(File::from(fds.remove(0)), buf),
            #[cfg(windows)]
            Path::RingCopy | Path::Ring => {
                let info = topic_info(size);
                let ctl = Mapping::new(&fds[2], CTL_LEN as usize, true)?;
                let mut it = fds.into_iter();
                let (ring, sig, _ctl) = (it.next().unwrap(), it.next().unwrap(), it.next());
                let (notify, release) = (it.next().unwrap(), it.next().unwrap());
                ack_event(&ctl, it.next().unwrap());
                let s = Subscriber::from_handles(ring, sig, [notify, release], info)?;
                Consumer::Ring {
                    s,
                    ctl,
                    buf,
                    next: 0,
                }
            }
            #[cfg(windows)]
            Path::RingLossless => {
                let info = TopicInfo {
                    cursor: Some(0),
                    ..lossless_info(size)
                };
                let mut it = fds.into_iter();
                let (ring, sig) = (it.next().unwrap(), it.next().unwrap());
                let ev = [it.next().unwrap(), it.next().unwrap()];
                let mut fds = serveslot_sdk::TopicFds::new(ring, sig);
                fds.events = Some(ev);
                fds.cursors = it.collect();
                Consumer::Lossless(Subscriber::open(fds, info)?)
            }
            #[cfg(windows)]
            _ => return Err(io::Error::other("not on Windows")),
            #[cfg(unix)]
            Path::RingCopy | Path::Ring => {
                let info = topic_info(size);
                let ctl = Mapping::new(&fds[2], CTL_LEN as usize, true)?;
                let mut it = fds.into_iter();
                let s = Subscriber::from_fds(it.next().unwrap(), it.next().unwrap(), info)?;
                Consumer::Ring {
                    s,
                    ctl,
                    buf,
                    next: 0,
                }
            }
            #[cfg(unix)]
            Path::RingLossless => {
                let info = TopicInfo {
                    cursor: Some(0),
                    ..lossless_info(size)
                };
                let mut it = fds.into_iter();
                let mut fds = serveslot_sdk::TopicFds::new(it.next().unwrap(), it.next().unwrap());
                fds.cursors = it.collect();
                Consumer::Lossless(Subscriber::open(fds, info)?)
            }
            #[cfg(unix)]
            Path::ShmInplace => {
                let cap = topic_info(size).capacity as u64;
                let len = (CTL_LEN + cap * size as u64) as usize;
                Consumer::Inplace {
                    m: Mapping::new(&fds[0], len, true)?,
                    cap,
                    size,
                    next: 0,
                }
            }
            #[cfg(unix)]
            Path::Tcp | Path::AfUnix => return Err(io::Error::other("Windows only")),
        })
    }

    /// Receives the next record and runs `f` on it once the bytes are
    /// available to the consumer; `f` gets the receive time in ns.
    /// `Ok(None)`: the producer is gone (EOF / timeout).
    pub fn recv<R>(&mut self, f: impl FnOnce(&[u8], u64) -> R) -> io::Result<Option<R>> {
        #[cfg(windows)]
        if let Consumer::Pending(l, path, size) = self {
            let l = l
                .take()
                .ok_or_else(|| io::Error::other("accept failed before"))?;
            *self = Self::accept(l, *path, *size)?;
        }
        match self {
            #[cfg(windows)]
            Consumer::Pending(..) => unreachable!("accepted above"),
            #[cfg(unix)]
            Consumer::Stream(s, buf) => match s.read_exact(buf) {
                Ok(()) => Ok(Some(f(buf, sys::now_ns()))),
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
                Err(e) => Err(e),
            },
            #[cfg(windows)]
            Consumer::Tcp(s, buf) => match s.read_exact(buf) {
                Ok(()) => Ok(Some(f(buf, sys::now_ns()))),
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
                Err(e) => Err(e),
            },
            #[cfg(windows)]
            Consumer::AfUnix(s, buf) => match s.read_exact(buf) {
                Ok(()) => Ok(Some(f(buf, sys::now_ns()))),
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
                Err(e) => Err(e),
            },
            Consumer::Pipe(p, buf) => match p.read_exact(buf) {
                Ok(()) => Ok(Some(f(buf, sys::now_ns()))),
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(None),
                Err(e) => Err(e),
            },
            Consumer::Grpc(srv, size) => match srv.recv() {
                Some(b) if b.len() == *size => Ok(Some(f(&b, sys::now_ns()))),
                Some(b) => Err(io::Error::other(format!(
                    "grpc record of {} bytes",
                    b.len()
                ))),
                None => Ok(None),
            },
            #[cfg(unix)]
            Consumer::Seqpacket(fd, buf) => {
                let r = rustix::net::recv(&*fd, &mut buf[..], RecvFlags::empty())?;
                match r.1 {
                    0 => Ok(None),
                    n if n == buf.len() => Ok(Some(f(buf, sys::now_ns()))),
                    n => Err(io::Error::other(format!("seqpacket record of {n} bytes"))),
                }
            }
            Consumer::Ring { s, ctl, buf, next } => {
                let Some(n) = s.recv_timeout(buf, Duration::from_secs(5)) else {
                    return Ok(None);
                };
                if n != buf.len() || s.lost() > 0 {
                    return Err(io::Error::other(format!(
                        "ring: len {n}, lost {}",
                        s.lost()
                    )));
                }
                let r = f(buf, sys::now_ns());
                *next += 1;
                sys::publish(ctl.u32_at(CTL_ACK), ctl.u32_at(CTL_PWAIT), *next as u32);
                Ok(Some(r))
            }
            Consumer::Lossless(s) => {
                let r = s.recv_with_timeout(Duration::from_secs(5), |b| f(b, sys::now_ns()));
                if s.lost() > 0 {
                    return Err(io::Error::other(format!("lossless: lost {}", s.lost())));
                }
                Ok(r)
            }
            #[cfg(unix)]
            Consumer::Inplace { m, cap, size, next } => {
                let (wseq, cwait) = (m.u32_at(CTL_WSEQ), m.u32_at(CTL_CWAIT));
                let want = *next as u32;
                let deadline = sys::now_ns() + 5_000_000_000;
                while wseq.load(Ordering::SeqCst) == want {
                    if sys::now_ns() > deadline {
                        return Ok(None);
                    }
                    sys::block_until(wseq, cwait, || {
                        wseq.load(Ordering::SeqCst) != want || sys::now_ns() > deadline
                    });
                }
                let off = CTL_LEN as usize + (*next % *cap) as usize * *size;
                // Reads the slot where it lies: the producer does not touch it
                // until we advance ACK (credit), so no seqlock copy is needed.
                let r = m.write_with(off, *size, |b| f(b, sys::now_ns()));
                *next += 1;
                sys::publish(m.u32_at(CTL_ACK), m.u32_at(CTL_PWAIT), *next as u32);
                Ok(Some(r))
            }
        }
    }
}
