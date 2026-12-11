//! Fan-out (faz-1/07c): one producer process, K consumer processes, every
//! consumer gets every record, losslessly. This is where copying transports
//! pay per consumer: the producer writes each record K times into sockets
//! (or K gRPC streams); on the shared ring it writes it once and every
//! consumer reads the same slot.
//!
//! Paths: `unix-stream` (K socketpairs), `grpc-stream` (K client streams),
//! `ring` (one core ring, K SDK subscribers that copy the
//! record out: what the SDK offers today), `shm-inplace` (one ring, K
//! consumers reading in place: what a zero-copy read API gives,
//! E-2), `ring-lossless` (the SDK's lossless topic with K cursors: every
//! subscriber reads the slot in place, the publisher waits for the slowest
//! through the ring's own cursors). Credit flow control on the other
//! shared paths: the producer waits until the slowest consumer has freed
//! the slot. On Windows (faz-3/07b) the socket path is AF_UNIX and gRPC
//! runs over TCP loopback; the consumer connects to an address the
//! producer listens on, and the rings wake through events.
//!
//! `serveslot-bench fanout [--paths a,b] [--consumers 1,2,4] [--size 1m]
//! [--records N] [--reps R] [--quick] [--out f.json]`; `fanout-run` and
//! `fanout-cons` are the processes (internal).

use std::fmt::Write as _;
use std::io::{Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

#[cfg(unix)]
use rustix::net::SocketType;
use serveslot_proto::layout;
use serveslot_proto::os::OwnedFd;
use serveslot_sdk::map::Mapping;
use serveslot_sdk::{Publisher, Subscriber, TopicInfo};

use crate::paths::{self, Path};
use crate::sys;

#[cfg(unix)]
const PATHS: [Path; 4] = [
    Path::UnixStream,
    Path::GrpcStream,
    Path::Ring,
    Path::ShmInplace,
];
#[cfg(windows)]
const PATHS: [Path; 4] = [
    Path::AfUnix,
    Path::GrpcStream,
    Path::Ring,
    Path::RingLossless,
];
const CTL_LEN: usize = 4096;
// Control page (u32 words): producer sleep flag, ack generation (bumped by
// every consumer after it acks), published sequence (in-place path), one
// ack word per consumer from ACK0.
const PWAIT: usize = 0;
const ACKGEN: usize = 4;
#[cfg(unix)]
const WSEQ: usize = 8;
const READY: usize = 12; // ring subscribers attached
const ACK0: usize = 64;
const MAX_CONSUMERS: usize = 64;

/// The ring's handles: ring, signal page, control page (Windows: and the
/// notify, release and ack-generation events).
fn ring_setup(size: usize) -> std::io::Result<Vec<OwnedFd>> {
    let info = paths::topic_info(size);
    #[allow(unused_mut)]
    let mut v = vec![
        paths::memfd("ring", info.ring_len)?,
        paths::memfd("signal", info.signal_len)?,
        paths::memfd("ctl", CTL_LEN as u64)?,
    ];
    #[cfg(windows)]
    for _ in 0..3 {
        v.push(serveslot_proto::platform::event()?);
    }
    Ok(v)
}

/// The lossless topic's handles for `k` subscribers: ring, signal page
/// (Windows: and the notify and release events), then one cursor page per
/// subscriber.
fn lossless_setup(size: usize, k: usize) -> std::io::Result<Vec<OwnedFd>> {
    let info = paths::lossless_info(size);
    let sig = paths::memfd("signal", info.signal_len)?;
    let mut v = vec![paths::memfd("ring", info.ring_len)?, sig];
    #[cfg(windows)]
    for _ in 0..2 {
        v.push(serveslot_proto::platform::event()?);
    }
    for _ in 0..k {
        v.push(paths::memfd("cursor", layout::CURSOR_PAGE_LEN as u64)?);
    }
    Ok(v)
}

/// Topic handles from what remains after ring and signal page: a
/// lossless topic's cursor pages (a publisher takes all, a subscriber with
/// a cursor its own).
fn topic_fds(
    ring: OwnedFd,
    sig: OwnedFd,
    rest: impl Iterator<Item = OwnedFd>,
    info: &TopicInfo,
    publisher: bool,
) -> serveslot_sdk::TopicFds {
    let mut fds = serveslot_sdk::TopicFds::new(ring, sig);
    if info.lossless {
        let pages: Vec<OwnedFd> = rest.collect();
        fds.cursors = match (publisher, info.cursor) {
            (true, _) => pages,
            (false, Some(i)) => pages.into_iter().skip(i as usize).take(1).collect(),
            (false, None) => Vec::new(),
        };
    }
    fds
}

fn clones(fds: &[OwnedFd]) -> Result<Vec<OwnedFd>, String> {
    fds.iter().map(|f| f.try_clone().map_err(err)).collect()
}

/// Maps a ring (or lossless topic) from `ring_setup`/`lossless_setup`
/// handles: (publisher or subscriber parts, control page if any).
fn publisher(fds: Vec<OwnedFd>, info: TopicInfo) -> Result<(Publisher, Option<Mapping>), String> {
    let ctl = (!info.lossless)
        .then(|| Mapping::new(&fds[2], CTL_LEN, true))
        .transpose()
        .map_err(err)?;
    let mut it = fds.into_iter();
    let (ring, sig) = (it.next().unwrap(), it.next().unwrap());
    #[cfg(windows)]
    {
        if ctl.is_some() {
            it.next();
        }
        let ev = [it.next().unwrap(), it.next().unwrap()];
        if let Some(c) = &ctl {
            serveslot_proto::platform::register_waker(word(c, ACKGEN), it.next().unwrap());
        }
        let mut fds = topic_fds(ring, sig, it, &info, true);
        fds.events = Some(ev);
        let p = Publisher::open(fds, info).map_err(err)?;
        Ok((p, ctl))
    }
    #[cfg(unix)]
    {
        let p = Publisher::open(topic_fds(ring, sig, it, &info, true), info).map_err(err)?;
        Ok((p, ctl))
    }
}

fn subscriber(fds: Vec<OwnedFd>, info: TopicInfo) -> Result<(Subscriber, Option<Mapping>), String> {
    let ctl = (!info.lossless)
        .then(|| Mapping::new(&fds[2], CTL_LEN, true))
        .transpose()
        .map_err(err)?;
    let mut it = fds.into_iter();
    let (ring, sig) = (it.next().unwrap(), it.next().unwrap());
    #[cfg(windows)]
    {
        if ctl.is_some() {
            it.next();
        }
        let ev = [it.next().unwrap(), it.next().unwrap()];
        if let Some(c) = &ctl {
            serveslot_proto::platform::register_waker(word(c, ACKGEN), it.next().unwrap());
        }
        let mut fds = topic_fds(ring, sig, it, &info, false);
        fds.events = Some(ev);
        let s = Subscriber::open(fds, info).map_err(err)?;
        Ok((s, ctl))
    }
    #[cfg(unix)]
    {
        let s = Subscriber::open(topic_fds(ring, sig, it, &info, false), info).map_err(err)?;
        Ok((s, ctl))
    }
}

fn word(m: &Mapping, off: usize) -> &AtomicU32 {
    m.u32_at(off)
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// Waits until record `seq` may be written: every consumer has acked
/// `seq - cap` (u32 sequence space).
fn wait_credit(ctl: &Mapping, k: usize, seq: u64, cap: u64) {
    let ok = || {
        (0..k).all(|i| {
            (seq as u32).wrapping_sub(word(ctl, ACK0 + 4 * i).load(Ordering::SeqCst)) < cap as u32
        })
    };
    let (gen, flag) = (word(ctl, ACKGEN), word(ctl, PWAIT));
    sys::block_until(gen, flag, || {
        gen.load(Ordering::SeqCst);
        ok()
    });
}

/// Consumer `i` has consumed `next` records.
fn ack(ctl: &Mapping, i: usize, next: u64) {
    word(ctl, ACK0 + 4 * i).store(next as u32, Ordering::SeqCst);
    let gen = word(ctl, ACKGEN);
    gen.fetch_add(1, Ordering::SeqCst);
    if word(ctl, PWAIT).load(Ordering::SeqCst) != 0 {
        sys::wake(gen);
    }
}

/// `fanout-cons <path> <size> <n> <index> <fd>...`: prints
/// `cons <user_s> <sys_s> <maxrss_kb> <last_ns> <ok>`.
pub fn cons(args: &[String]) -> Result<(), String> {
    let [path, size, n, idx, fds @ ..] = args else {
        return Err("fanout-cons: bad arguments".into());
    };
    let path = Path::from_name(path).ok_or("unknown path")?;
    let size: usize = size.parse().map_err(err)?;
    let n: u64 = n.parse().map_err(err)?;
    let idx: usize = idx.parse().map_err(err)?;
    let addr = path.addressed().then(|| fds[0].clone());
    let fds: Vec<OwnedFd> = if addr.is_some() {
        Vec::new()
    } else {
        fds.iter()
            .map(|f| sys::take(f))
            .collect::<std::io::Result<_>>()
            .map_err(err)?
    };
    #[allow(unused_mut)]
    let mut fds = fds;
    let u0 = sys::usage();
    let mut good = true;
    let mut sum = 0u64;
    let mut grpc = None;
    let mut check = |b: &[u8], want: u64| {
        let s = paths::inspect(b);
        good &= s.ok && s.seq == want;
        sum = sum.wrapping_add(s.sum);
    };
    match path {
        Path::UnixStream | Path::AfUnix => {
            let mut s = consumer_stream(path, &mut fds, addr.as_deref())?;
            let mut buf = vec![0u8; size];
            for want in 0..n {
                s.read_exact(&mut buf).map_err(err)?;
                check(&buf, want);
            }
        }
        Path::GrpcStream => {
            #[cfg(unix)]
            let mut srv = crate::grpc::GrpcServer::start(fds.remove(0)).map_err(err)?;
            #[cfg(windows)]
            let mut srv = {
                let s = std::net::TcpStream::connect(addr.as_deref().unwrap_or("")).map_err(err)?;
                crate::grpc::GrpcServer::start_tcp(s).map_err(err)?
            };
            for want in 0..n {
                let b = srv.recv().ok_or("grpc stream ended")?;
                check(&b, want);
            }
            grpc = Some(srv);
        }
        Path::RingLossless => {
            let info = TopicInfo {
                cursor: Some(idx as u32),
                ..paths::lossless_info(size)
            };
            let (mut s, _) = subscriber(fds, info)?;
            for want in 0..n {
                s.recv_with_timeout(Duration::from_secs(10), |b| check(b, want))
                    .ok_or("lossless: timeout")?;
                if s.lost() > 0 {
                    return Err(format!("lossless: lost {}", s.lost()));
                }
            }
        }
        Path::Ring => {
            let info = paths::topic_info(size);
            let (mut s, ctl) = subscriber(fds, info)?;
            let ctl = ctl.expect("ring has a control page");
            // Attached at the newest record (none yet): tell the producer,
            // which publishes only once every subscriber is ready.
            let ready = word(&ctl, READY);
            ready.fetch_add(1, Ordering::SeqCst);
            sys::wake(ready);
            let mut buf = vec![0u8; size];
            for want in 0..n {
                let got = s
                    .recv_timeout(&mut buf, Duration::from_secs(10))
                    .ok_or("ring: timeout")?;
                if got != size || s.lost() > 0 {
                    return Err(format!("ring: len {got} lost {}", s.lost()));
                }
                check(&buf, want);
                ack(&ctl, idx, want + 1);
            }
        }
        #[cfg(unix)]
        Path::ShmInplace => {
            let cap = paths::topic_info(size).capacity as u64;
            let m = Mapping::new(&fds[0], CTL_LEN + cap as usize * size, true).map_err(err)?;
            let wseq = word(&m, WSEQ);
            for want in 0..n {
                let mut spins = 0;
                while wseq.load(Ordering::SeqCst) == want as u32 {
                    sys::wait(wseq, want as u32, Duration::from_millis(100));
                    spins += 1;
                    if spins > 100 {
                        return Err("inplace: timeout".into());
                    }
                }
                let off = CTL_LEN + (want % cap) as usize * size;
                m.write_with(off, size, |b| check(b, want));
                ack(&m, idx, want + 1);
            }
        }
        _ => return Err("path not supported for fan-out".into()),
    }
    let u = sys::usage().since(&u0);
    eprintln!("checksum {sum:x}");
    println!(
        "cons {} {} {} {} {}",
        u.user_s,
        u.sys_s,
        u.maxrss_kb,
        sys::now_ns(),
        u8::from(good)
    );
    // gRPC: keep serving until the client closes its stream, so it gets the
    // call's reply (dropping the server first breaks the client's finish).
    if let Some(mut srv) = grpc {
        use std::io::Write as _;
        let _ = std::io::stdout().flush();
        while srv.recv().is_some() {}
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// The consumer's end of a socket path.
#[allow(unused_variables)]
fn consumer_stream(
    path: Path,
    fds: &mut Vec<OwnedFd>,
    addr: Option<&str>,
) -> Result<Box<dyn Read>, String> {
    #[cfg(unix)]
    return Ok(Box::new(UnixStream::from(fds.remove(0))));
    #[cfg(windows)]
    return Ok(Box::new(
        crate::afunix::UnixSock::connect(std::path::Path::new(addr.unwrap_or(""))).map_err(err)?,
    ));
}

fn spawn(args: &[String], fds: Vec<OwnedFd>) -> Result<Child, String> {
    let fds: Vec<OwnedFd> = fds
        .into_iter()
        .map(sys::inheritable)
        .collect::<std::io::Result<_>>()
        .map_err(err)?;
    let child = Command::new(std::env::current_exe().map_err(err)?)
        .args(args)
        .args(fds.iter().map(sys::raw))
        .stdout(Stdio::piped())
        .spawn()
        .map_err(err)?;
    sys::bind_child(&child);
    drop(fds); // the child has its copies; ours close here
    Ok(child)
}

enum Out {
    Socks(Vec<Box<dyn Write>>),
    Lossless(Publisher),
    Grpc(Vec<crate::grpc::GrpcClient>),
    Ring(Publisher, Mapping, u64),
    #[cfg(unix)]
    Inplace(Mapping, u64),
}

/// `fanout-run <path> <size> <n> <k>`: spawns K consumers, produces, prints
/// `fan <secs> <prod_user> <prod_sys> <cons_user> <cons_sys> <ok>`.
pub fn run_one(args: &[String]) -> Result<(), String> {
    let [path_s, size_s, n_s, k_s] = args else {
        return Err("fanout-run: bad arguments".into());
    };
    let path = Path::from_name(path_s).ok_or("unknown path")?;
    let size: usize = size_s.parse().map_err(err)?;
    let n: u64 = n_s.parse().map_err(err)?;
    let k: usize = k_s.parse().map_err(err)?;
    if k == 0 || k > MAX_CONSUMERS.min(layout::MAX_CURSORS) {
        return Err("consumers: 1..64".into());
    }
    let child_args = |i: usize| -> Vec<String> {
        vec![
            "fanout-cons".into(),
            path_s.clone(),
            size_s.clone(),
            n_s.clone(),
            i.to_string(),
        ]
    };
    let mut children = Vec::new();
    let mut out = match path {
        #[cfg(windows)]
        Path::AfUnix => {
            let mut socks: Vec<Box<dyn Write>> = Vec::new();
            for i in 0..k {
                let p = crate::afunix::temp_path();
                let l = crate::afunix::UnixSock::listen(&p).map_err(err)?;
                let mut a = child_args(i);
                a.push(p.display().to_string());
                children.push(spawn(&a, vec![])?);
                socks.push(Box::new(l.accept().map_err(err)?));
                let _ = std::fs::remove_file(&p);
            }
            Out::Socks(socks)
        }
        #[cfg(windows)]
        Path::GrpcStream => {
            let mut clients = Vec::new();
            for i in 0..k {
                let l = std::net::TcpListener::bind("127.0.0.1:0").map_err(err)?;
                let mut a = child_args(i);
                a.push(l.local_addr().map_err(err)?.to_string());
                children.push(spawn(&a, vec![])?);
                let (s, _) = l.accept().map_err(err)?;
                clients.push(crate::grpc::GrpcClient::connect_tcp(s, true).map_err(err)?);
            }
            Out::Grpc(clients)
        }
        Path::RingLossless => {
            let fds = lossless_setup(size, k).map_err(err)?;
            for i in 0..k {
                children.push(spawn(&child_args(i), clones(&fds)?)?);
            }
            // A cursor counts once its subscriber joined: publish only
            // when all K have (as the ring path waits for READY).
            let info = paths::lossless_info(size);
            let sig = Mapping::new(&fds[1], info.signal_len as usize, true).map_err(err)?;
            let joins = word(&sig, layout::SIGNAL_OFF_JOINS);
            let deadline = sys::now_ns() + 30_000_000_000;
            loop {
                let j = joins.load(Ordering::SeqCst);
                if j as usize >= k {
                    break;
                }
                if sys::now_ns() > deadline {
                    return Err(format!("only {j} of {k} subscribers joined"));
                }
                sys::wait(joins, j, Duration::from_millis(100));
            }
            let (mut p, _) = publisher(fds, info)?;
            p.set_send_timeout(Some(Duration::from_secs(10)));
            Out::Lossless(p)
        }
        #[cfg(unix)]
        Path::UnixStream | Path::GrpcStream => {
            let mut mine = Vec::new();
            for i in 0..k {
                let (a, b) = crate::sys::socket_pair(SocketType::STREAM).map_err(err)?;
                children.push(spawn(&child_args(i), vec![b])?);
                mine.push(a);
            }
            if path == Path::UnixStream {
                Out::Socks(
                    mine.into_iter()
                        .map(|fd| Box::new(UnixStream::from(fd)) as Box<dyn Write>)
                        .collect(),
                )
            } else {
                Out::Grpc(
                    mine.into_iter()
                        .map(|fd| crate::grpc::GrpcClient::connect(fd, true))
                        .collect::<std::io::Result<_>>()
                        .map_err(err)?,
                )
            }
        }
        Path::Ring => {
            let info = paths::topic_info(size);
            let fds = ring_setup(size).map_err(err)?;
            // Subscribers attach before the first record is published.
            for i in 0..k {
                children.push(spawn(&child_args(i), clones(&fds)?)?);
            }
            let (p, ctl_map) = publisher(fds, info)?;
            let ctl_map = ctl_map.expect("ring has a control page");
            let ready = word(&ctl_map, READY);
            let deadline = sys::now_ns() + 30_000_000_000;
            loop {
                let r = ready.load(Ordering::SeqCst);
                if r as usize >= k {
                    break;
                }
                if sys::now_ns() > deadline {
                    return Err(format!("only {r} of {k} subscribers attached"));
                }
                sys::wait(ready, r, Duration::from_millis(100));
            }
            Out::Ring(p, ctl_map, u64::from(info.capacity))
        }
        #[cfg(unix)]
        Path::ShmInplace => {
            let cap = u64::from(paths::topic_info(size).capacity);
            let fd = paths::memfd("inplace", CTL_LEN as u64 + cap * size as u64).map_err(err)?;
            for i in 0..k {
                children.push(spawn(&child_args(i), vec![fd.try_clone().map_err(err)?])?);
            }
            let m = Mapping::new(&fd, CTL_LEN + cap as usize * size, true).map_err(err)?;
            Out::Inplace(m, cap)
        }
        _ => return Err("path not supported for fan-out".into()),
    };

    let u0 = sys::usage();
    let start = sys::now_ns();
    let mut buf = vec![0u8; size];
    for seq in 0..n {
        match &mut out {
            Out::Socks(socks) => {
                paths::fill(&mut buf, seq);
                for s in socks.iter_mut() {
                    s.write_all(&buf).map_err(err)?;
                }
            }
            Out::Grpc(clients) => {
                paths::fill(&mut buf, seq);
                for c in clients.iter_mut() {
                    c.send(&buf).map_err(err)?;
                }
            }
            Out::Lossless(p) => {
                p.send_with(size, |b| paths::fill(b, seq)).map_err(err)?;
            }
            Out::Ring(p, ctl, cap) => {
                wait_credit(ctl, k, seq, *cap);
                p.send_with(size, |b| paths::fill(b, seq)).map_err(err)?;
            }
            #[cfg(unix)]
            Out::Inplace(m, cap) => {
                wait_credit(m, k, seq, *cap);
                let off = CTL_LEN + (seq % *cap) as usize * size;
                m.write_with(off, size, |b| paths::fill(b, seq));
                let w = word(m, WSEQ);
                w.store(seq as u32 + 1, Ordering::SeqCst);
                // Several consumers may sleep on WSEQ: always wake.
                sys::wake(w);
            }
        }
    }
    if let Out::Grpc(clients) = &mut out {
        for c in clients.iter_mut() {
            c.finish().map_err(err)?;
        }
    }
    let prod = sys::usage().since(&u0);
    let (mut cu, mut cs, mut last, mut ok) = (0f64, 0f64, 0u64, true);
    for c in children {
        let o = c.wait_with_output().map_err(err)?;
        let text = String::from_utf8_lossy(&o.stdout);
        let line = text
            .lines()
            .find_map(|l| l.strip_prefix("cons "))
            .ok_or_else(|| format!("consumer failed: {}", text.trim()))?;
        let v: Vec<&str> = line.split(' ').collect();
        cu += v[0].parse::<f64>().map_err(err)?;
        cs += v[1].parse::<f64>().map_err(err)?;
        last = last.max(v[3].parse().map_err(err)?);
        ok &= v[4] == "1" && o.status.success();
    }
    drop(out);
    println!(
        "fan {} {} {} {} {} {}",
        (last - start) as f64 / 1e9,
        prod.user_s,
        prod.sys_s,
        cu,
        cs,
        u8::from(ok)
    );
    Ok(())
}

struct Run {
    secs: f64,
    prod_cpu: f64,
    cons_cpu: f64,
}

/// `fanout ...`: every path at every consumer count; table + JSON.
pub fn run(args: &[String]) -> Result<(), String> {
    let mut paths_v = PATHS.to_vec();
    let mut ks = vec![1usize, 2, 4];
    let (mut size, mut records, mut reps) = (1usize << 20, 2000u64, 3usize);
    let (mut out, mut quick) = (None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut v = || it.next().cloned().ok_or(format!("{a}: value missing"));
        match a.as_str() {
            "--paths" => {
                paths_v = v()?
                    .split(',')
                    .map(|p| Path::from_name(p).ok_or(format!("unknown path {p}")))
                    .collect::<Result<_, _>>()?
            }
            "--consumers" => {
                ks = v()?
                    .split(',')
                    .map(|x| x.parse().map_err(err))
                    .collect::<Result<_, _>>()?
            }
            "--size" => size = crate::parse_size(&v()?).ok_or("bad size")?,
            "--records" => records = v()?.parse().map_err(err)?,
            "--reps" => reps = v()?.parse().map_err(err)?,
            "--out" => out = Some(v()?),
            "--quick" => quick = true,
            _ => return Err(format!("fanout: unknown argument {a}")),
        }
    }
    if quick {
        records = records.min(200);
        reps = reps.min(1);
    }
    let exe = std::env::current_exe().map_err(err)?;
    let mut table = format!(
        "{:<16} {:>3} {:>14} {:>12} {:>12} {:>10}\n",
        "path", "K", "delivered MB/s", "rec/s", "CPU s/GB", "prod CPU%"
    );
    let mut points = Vec::new();
    for &path in &paths_v {
        for &k in &ks {
            let mut runs = Vec::new();
            let mut failure = None;
            for rep in 0..=reps {
                let o = Command::new(&exe)
                    .args([
                        "fanout-run",
                        path.name(),
                        &size.to_string(),
                        &records.to_string(),
                    ])
                    .arg(k.to_string())
                    .stderr(Stdio::piped())
                    .output()
                    .map_err(err)?;
                let text = String::from_utf8_lossy(&o.stdout);
                let parsed = text.lines().find_map(|l| {
                    let v: Vec<f64> = l
                        .strip_prefix("fan ")?
                        .split(' ')
                        .filter_map(|x| x.parse().ok())
                        .collect();
                    (v.len() == 6 && v[5] == 1.0).then(|| Run {
                        secs: v[0],
                        prod_cpu: v[1] + v[2],
                        cons_cpu: v[3] + v[4],
                    })
                });
                match parsed {
                    Some(r) if o.status.success() => {
                        if rep > 0 {
                            runs.push(r)
                        }
                    }
                    _ => {
                        let e = String::from_utf8_lossy(&o.stderr);
                        failure = Some(e.lines().last().unwrap_or("no output").to_string());
                        break;
                    }
                }
            }
            if let Some(f) = failure {
                let _ = writeln!(table, "{:<16} {k:>3} failed: {f}", path.name());
                points.push(format!(
                    "{{\"path\": \"{}\", \"consumers\": {k}, \"status\": \"failed\", \"error\": \"{}\"}}",
                    path.name(),
                    crate::esc(&f)
                ));
                continue;
            }
            let gb = (records as f64 * size as f64 * k as f64) / 1e9;
            let med = |f: &dyn Fn(&Run) -> f64| crate::median(runs.iter().map(f).collect());
            let mb_s = med(&|r| gb * 1e3 / r.secs);
            let rec_s = med(&|r| records as f64 / r.secs);
            let cpu_gb = med(&|r| (r.prod_cpu + r.cons_cpu) / gb);
            let prod_pct = med(&|r| r.prod_cpu / r.secs * 100.0);
            let _ = writeln!(
                table,
                "{:<16} {k:>3} {mb_s:>14.0} {rec_s:>12.0} {cpu_gb:>12.3} {prod_pct:>10.0}",
                path.name()
            );
            let runs_json: Vec<String> = runs
                .iter()
                .map(|r| {
                    format!(
                        "{{\"secs\": {:.4}, \"producer_cpu_s\": {:.4}, \"consumers_cpu_s\": {:.4}}}",
                        r.secs, r.prod_cpu, r.cons_cpu
                    )
                })
                .collect();
            points.push(format!(
                "{{\"path\": \"{}\", \"consumers\": {k}, \"status\": \"ok\", \"median\": {{\"delivered_mb_s\": {mb_s:.1}, \
                 \"records_s\": {rec_s:.1}, \"cpu_s_per_gb_delivered\": {cpu_gb:.4}, \"producer_cpu_percent\": {prod_pct:.1}}}, \
                 \"runs\": [{}]}}",
                path.name(),
                runs_json.join(", ")
            ));
        }
    }
    print!("{table}");
    if let Some(out) = out {
        let json = format!(
            "{{\"bench\": \"fan-out\", \"machine\": {}, \"record_bytes\": {size}, \"records\": {records}, \"reps\": {reps}, \
             \"quick\": {quick},\n \"workload\": \"one producer process fills every record once; K consumer processes each receive every record and read every byte; lossless (sockets/gRPC by backpressure, shared paths by credit from the slowest consumer); delivered = K x records x size; median of reps after 1 warm-up\",\n \
             \"note\": \"ring = core ring used directly, subscribers copy out (SDK today); shm-inplace = consumers read slots in place (needs E-2 in the SDK); ring-lossless = SDK lossless topic, K cursors, subscribers read in place\",\n \
             \"socket_buffers\": \"{}\",\n \
             \"points\": [\n  {}\n ]}}\n",
            crate::machine_json(),
            crate::sys::sockbuf().map_or("default".to_string(), |n| format!("{n} bytes")),
            points.join(",\n  ")
        );
        std::fs::write(&out, json).map_err(err)?;
        println!("wrote {out}");
    }
    Ok(())
}

/// One idle row (faz-3/07d): CPU seconds this process spends while one
/// subscriber thread waits `secs` for a record that comes only at the end,
/// the CPU cycles where the OS counts them (Windows) and the wake-up
/// latency (ns) of that record. `None`: baseline, the process only sleeps.
fn idle_row(path: Option<Path>, secs: f64) -> Result<(f64, Option<u64>, u64), String> {
    let cpu = || {
        let u = sys::usage();
        (u.user_s + u.sys_s, sys::cycles())
    };
    let diff = |a: (f64, Option<u64>), b: (f64, Option<u64>)| {
        (b.0 - a.0, a.1.zip(b.1).map(|(x, y)| y.saturating_sub(x)))
    };
    let wait = Duration::from_secs_f64(secs);
    let size = 64;
    let (fds, info) = match path {
        None => {
            let before = cpu();
            std::thread::sleep(wait);
            let (c, cy) = diff(before, cpu());
            return Ok((c, cy, 0));
        }
        Some(Path::RingLossless) => (
            lossless_setup(size, 1).map_err(err)?,
            paths::lossless_info(size),
        ),
        Some(_) => (ring_setup(size).map_err(err)?, paths::topic_info(size)),
    };
    let (mut p, _ctl) = publisher(clones(&fds)?, info)?;
    let (mut s, _sctl) = subscriber(fds, info)?;
    let t = std::thread::spawn(move || {
        let mut buf = vec![0u8; size];
        s.recv(&mut buf);
        sys::now_ns()
    });
    std::thread::sleep(Duration::from_millis(50));
    let before = cpu();
    std::thread::sleep(wait);
    let (idle, cy) = diff(before, cpu());
    let sent = sys::now_ns();
    p.send(&[1u8; 64]).map_err(err)?;
    let woke = t.join().map_err(|_| "subscriber panicked")?;
    Ok((idle, cy, woke.saturating_sub(sent)))
}

/// `idle [--seconds S] [--reps R] [--out f.json]`: CPU of a subscriber
/// waiting on an idle topic (core ring and lossless topic) against a
/// process that only sleeps.
pub fn idle(args: &[String]) -> Result<(), String> {
    let (mut secs, mut reps, mut out) = (10.0f64, 3usize, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut v = || it.next().cloned().ok_or(format!("{a}: value missing"));
        match a.as_str() {
            "--seconds" => secs = v()?.parse().map_err(err)?,
            "--reps" => reps = v()?.parse().map_err(err)?,
            "--out" => out = Some(v()?),
            _ => return Err(format!("idle: unknown argument {a}")),
        }
    }
    let mut rows = String::new();
    println!("path            cpu ms/s (median)   Mcycles/s   wake us (median)");
    for (name, path) in [
        ("sleep-baseline", None),
        ("ring", Some(Path::Ring)),
        ("ring-lossless", Some(Path::RingLossless)),
    ] {
        let mut cpu = Vec::new();
        let mut wake = Vec::new();
        let mut cycles = Vec::new();
        for _ in 0..reps {
            let (c, cy, w) = idle_row(path, secs)?;
            cpu.push(c * 1e3 / secs);
            cycles.extend(cy.map(|n| n as f64 / secs / 1e6));
            wake.push(w as f64 / 1e3);
        }
        let (mc, mw) = (crate::median(cpu.clone()), crate::median(wake.clone()));
        let my = if cycles.is_empty() {
            "-".to_string()
        } else {
            format!("{:.3}", crate::median(cycles.clone()))
        };
        println!("{name:<15} {mc:>17.3} {my:>11} {mw:>18.1}");
        let list = |v: &[f64]| {
            v.iter()
                .map(|x| format!("{x:.4}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let _ = write!(
            rows,
            "{}\n    {{\"path\": \"{name}\", \"cpu_ms_per_s\": [{}], \"cpu_ms_per_s_median\": {mc:.4}, \"mcycles_per_s\": [{}], \"wake_us\": [{}], \"wake_us_median\": {mw:.1}}}",
            if rows.is_empty() { "" } else { "," },
            list(&cpu),
            list(&cycles),
            list(&wake)
        );
    }
    if let Some(out) = out {
        let json = format!(
            "{{\"bench\": \"idle-wait\", \"machine\": {}, \"seconds\": {secs}, \"reps\": {reps}, \
             \"note\": \"one subscriber thread blocked in recv on an idle topic; process CPU while the main thread sleeps (Windows CPU times are 15.6 ms ticks: see mcycles_per_s, QueryProcessCycleTime); wake = one record sent after the wait\", \
             \"rows\": [{rows}\n  ]}}\n",
            crate::machine_json()
        );
        std::fs::write(&out, json).map_err(err)?;
    }
    Ok(())
}
