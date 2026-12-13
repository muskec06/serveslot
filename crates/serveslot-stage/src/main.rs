//! Chain stage for the Docker comparison (faz-0/03c). The same static binary
//! runs as a Serveslot plugin (shared-memory bus) or in a container (Unix
//! stream socket on a shared volume).
//!
//! `serveslot-stage src <size> <interval_us> [--socket <path>] [--topic <t>]`
//! `serveslot-stage sink <size> <n> <result.json> [--socket <path>] [--copy]`
//!   (reads lossless records in place unless `--copy`)
//! `serveslot-stage ticker <interval_ms>` prints `tick N` lines (log checks)
//! `serveslot-stage crash <after_ms>` prints a line and exits 3 (restart checks)
//! `serveslot-stage hog <mb_per_s>` touches ever more memory (memory limit checks)
//! `serveslot-stage spin` burns CPU on one thread (CPU limit checks)
//!
//! Record: `seq: u64 | realtime_ns: u64 | tags: [u8; 8] | body`; the source
//! fills tags and body with `seq as u8`, relays in other languages may write
//! the tags (faz-1/05). The sink writes, after `n` records: first-record time
//! (Unix ms), latency percentiles, records whose body is not the expected fill
//! (`bad`) and the last record's tags (hex), then keeps running until killed
//! (memory is measured while everything runs).

use std::io::{self, Read, Write};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Bus topic unless `--topic` names another.
const TOPIC: &str = "chain/data";

fn topic(args: &[String]) -> &str {
    args.iter()
        .position(|a| a == "--topic")
        .and_then(|i| args.get(i + 1))
        .map_or(TOPIC, String::as_str)
}

fn now_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
}

use sock::Sock;

enum Out {
    Bus(serveslot_sdk::Publisher),
    Sock(Sock),
}

enum In {
    Bus(Box<serveslot_sdk::Subscriber>),
    Sock(Sock),
}

/// Socket mode (the container side of the Docker comparison): Unix stream
/// sockets.
#[cfg(unix)]
mod sock {
    use std::io;
    use std::os::unix::net::{UnixListener, UnixStream};

    pub type Sock = UnixStream;

    /// `SERVESLOT_BENCH_SOCKBUF=<bytes>`: send/receive buffer size of the
    /// socket mode (comparisons on macOS, whose default is 8 KiB; D-031).
    fn sockbuf(s: UnixStream) -> io::Result<UnixStream> {
        if let Some(n) = std::env::var("SERVESLOT_BENCH_SOCKBUF")
            .ok()
            .and_then(|v| v.parse().ok())
        {
            rustix::net::sockopt::set_socket_send_buffer_size(&s, n)?;
            rustix::net::sockopt::set_socket_recv_buffer_size(&s, n)?;
        }
        Ok(s)
    }

    pub fn connect(path: &str) -> io::Result<Sock> {
        sockbuf(UnixStream::connect(path)?)
    }

    pub fn accept(path: &str) -> io::Result<Sock> {
        let _ = std::fs::remove_file(path);
        let l = UnixListener::bind(path)?;
        sockbuf(l.accept()?.0)
    }
}

/// Windows: no socket mode yet (the Windows comparison is faz-3/07).
#[cfg(windows)]
mod sock {
    use std::io;

    pub enum Sock {}

    impl io::Read for Sock {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            match *self {}
        }
    }

    impl io::Write for Sock {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            match *self {}
        }
        fn flush(&mut self) -> io::Result<()> {
            match *self {}
        }
    }

    fn unsupported() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "socket mode is not available on Windows yet",
        )
    }

    pub fn connect(_path: &str) -> io::Result<Sock> {
        Err(unsupported())
    }

    pub fn accept(_path: &str) -> io::Result<Sock> {
        Err(unsupported())
    }
}

fn src(size: usize, interval: Duration, socket: Option<&str>, topic: &str) -> io::Result<()> {
    let mut out = match socket {
        Some(p) => {
            // The sink container may start later: retry for 60 s.
            let end = Instant::now() + Duration::from_secs(60);
            loop {
                match sock::connect(p) {
                    Ok(s) => break Out::Sock(s),
                    Err(e) if e.kind() == io::ErrorKind::Unsupported => return Err(e),
                    Err(e) if Instant::now() > end => return Err(e),
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        }
        None => Out::Bus(serveslot_sdk::Client::from_env()?.publisher(topic)?),
    };
    let mut buf = vec![0u8; size];
    let start = Instant::now();
    for seq in 0u64.. {
        let target = start + interval * seq as u32;
        if let Some(d) = target.checked_duration_since(Instant::now()) {
            std::thread::sleep(d);
        }
        let fill = |b: &mut [u8]| {
            b.fill(seq as u8);
            b[..8].copy_from_slice(&seq.to_le_bytes());
            b[8..16].copy_from_slice(&now_ns().to_le_bytes());
        };
        match &mut out {
            // Written straight into the ring slot (no staging buffer).
            Out::Bus(p) => {
                p.send_with(size, fill)?;
            }
            Out::Sock(s) => {
                fill(&mut buf);
                s.write_all(&buf)?
            }
        }
    }
    Ok(())
}

fn sink(size: usize, n: usize, result: &str, socket: Option<&str>, topic: &str) -> io::Result<()> {
    let mut input = match socket {
        Some(p) => In::Sock(sock::accept(p)?),
        None => In::Bus(Box::new(
            serveslot_sdk::Client::from_env()?.subscriber(topic)?,
        )),
    };
    // --copy: copy each record out before reading it, even when it could
    // be read in place (to compare the two).
    let copy = std::env::args().any(|a| a == "--copy");
    // --repeat: write a fresh result for every n records, for ever (soak
    // runs, faz-5/02); `lost` then counts the records lost in that batch.
    let repeat = std::env::args().any(|a| a == "--repeat");
    let mut buf = vec![0u8; size];
    let mut lost_before = 0;
    loop {
        let mut lat = Vec::with_capacity(n);
        let mut first_ms = 0.0;
        let mut sum = 0u64;
        let mut bad = 0u64;
        let mut tags = String::new();
        while lat.len() < n {
            // Read every byte, as a real consumer would: in place on a lossless
            // topic (zero copy), from a copy otherwise.
            let mut inspect = |b: &[u8]| {
                let stamp = u64::from_le_bytes(b[8..16].try_into().unwrap());
                sum = b.iter().fold(sum, |a, &x| a.wrapping_add(u64::from(x)));
                if b.len() >= 24 {
                    let fill = b[0];
                    bad += u64::from(b[24..].iter().any(|&x| x != fill));
                    tags = b[16..24].iter().map(|x| format!("{x:02x}")).collect();
                }
                stamp
            };
            let stamp = match &mut input {
                In::Bus(s) if copy => {
                    let n = s.recv(&mut buf);
                    inspect(&buf[..n])
                }
                In::Bus(s) => s.recv_with(&mut inspect),
                In::Sock(s) => {
                    s.read_exact(&mut buf)?;
                    inspect(&buf)
                }
            };
            let now = now_ns();
            if lat.is_empty() {
                first_ms = now as f64 / 1e6;
            }
            lat.push(now.saturating_sub(stamp) / 1000);
        }
        let last_ms = now_ns() as f64 / 1e6;
        let lost_total = match &input {
            In::Bus(s) => s.lost(),
            In::Sock(_) => 0,
        };
        let lost = lost_total - lost_before;
        lost_before = lost_total;
        lat.sort_unstable();
        let p = |q: f64| lat[((lat.len() - 1) as f64 * q).round() as usize];
        let json = format!(
        "{{\"first_unix_ms\": {first_ms:.1}, \"last_unix_ms\": {last_ms:.1}, \"records\": {n}, \"lost\": {lost}, \"p50_us\": {}, \"p99_us\": {}, \"max_us\": {}, \"checksum\": {sum}, \"bad\": {bad}, \"tags\": \"{tags}\"}}\n",
        p(0.5),
        p(0.99),
        lat[lat.len() - 1]
    );
        let tmp = format!("{result}.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, result)?;
        if !repeat {
            break;
        }
    }
    loop {
        // Keep draining so the source never blocks; memory stays as in steady state.
        match &mut input {
            In::Bus(s) => {
                s.recv(&mut buf);
            }
            In::Sock(s) => s.read_exact(&mut buf)?,
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let socket = args
        .iter()
        .position(|a| a == "--socket")
        .and_then(|i| args.get(i + 1))
        .map(String::as_str);
    let num = |i: usize| -> u64 {
        args.get(i)
            .and_then(|v| v.parse().ok())
            .unwrap_or_else(|| usage())
    };
    let r = match args.first().map(String::as_str) {
        Some("src") => src(
            num(1) as usize,
            Duration::from_micros(num(2)),
            socket,
            topic(&args),
        ),
        Some("ticker") => {
            let every = Duration::from_millis(num(1));
            for n in 0u64.. {
                println!("tick {n}");
                std::thread::sleep(every);
            }
            Ok(())
        }
        Some("crash") => {
            println!("crash in {} ms", num(1));
            std::thread::sleep(Duration::from_millis(num(1)));
            std::process::exit(3)
        }
        Some("hog") => {
            let per_step = num(1) as usize * 1024 * 1024 / 10;
            let mut held: Vec<Vec<u8>> = Vec::new();
            loop {
                // Touch every page so it is really charged to the cgroup.
                held.push(vec![1u8; per_step]);
                println!("hog {} MiB", (held.len() * per_step) >> 20);
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        Some("spin") => {
            println!("spin");
            let mut x = 0u64;
            loop {
                x = std::hint::black_box(x.wrapping_mul(6364136223846793005).wrapping_add(1));
            }
        }
        Some("sink") => match args.get(3) {
            Some(res) => sink(num(1) as usize, num(2) as usize, res, socket, topic(&args)),
            None => usage(),
        },
        _ => usage(),
    };
    if let Err(e) = r {
        eprintln!("serveslot-stage: {e}");
        std::process::exit(1);
    }
}

fn usage() -> ! {
    eprintln!("usage: serveslot-stage src <size> <interval_us> [--socket p] | sink <size> <n> <result> [--socket p]");
    std::process::exit(2)
}
