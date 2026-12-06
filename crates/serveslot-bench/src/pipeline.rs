//! Media pipeline (faz-1/07a): source -> filter -> sink, three processes,
//! raw 1080p RGB frames (6 220 800 bytes), the same work on every transport.
//!
//! - source: fills each frame (`paths::fill`: seq, timestamp, body bytes =
//!   `seq as u8`) and sends it, paced (`--fps`) or as fast as credit allows;
//! - filter: the WASM comparison's native filter (gain 1.5, saturating) from
//!   the received frame into the outgoing one; seq and timestamp pass through;
//! - sink: a summary of every frame (256-bin histogram of all bytes, as an
//!   encoder's analysis pass would read them), checks sampled bytes, and
//!   records end-to-end latency (source stamp -> summary done).
//!
//! Each link is a `paths::Path`: copies per link as `Path::copies` says; the
//! ring paths use the core ring directly (memfds handed to child
//! processes). The same stages as plugins under serveslotd: `plugin.rs`.
//!
//! `serveslot-bench pipeline [--paths a,b] [--frames N] [--fps F,..] [--reps R]
//! [--size BYTES] [--quick] [--out f.json]`; `pipe-sink`, `pipe-filter`,
//! `pipe-src` are the stages (internal).

use std::fmt::Write as _;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::paths::{self, Consumer, Path, Producer};
use crate::{filter_fn, sys};

/// 1920 x 1080 x 3 bytes (RGB24).
pub const FRAME_1080P: usize = 1920 * 1080 * 3;
const DEFAULT_PATHS: [Path; 7] = [
    Path::UnixStream,
    Path::RingCopy,
    Path::Ring,
    Path::ShmInplace,
    Path::RingLossless,
    Path::GrpcUnary,
    Path::GrpcStream,
];

fn gain(b: u8) -> u8 {
    (u16::from(b) * 3 / 2).min(255) as u8
}

fn parse<T: std::str::FromStr>(s: &str, what: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("bad {what}: {s}"))
}

fn fds(args: &[String]) -> Result<Vec<std::os::fd::OwnedFd>, String> {
    args.iter()
        .map(|f| sys::take(f))
        .collect::<std::io::Result<_>>()
        .map_err(|e| e.to_string())
}

fn usage_line(stage: &str, u: &sys::Usage) -> String {
    format!("stage {stage} {} {} {}", u.user_s, u.sys_s, u.maxrss_kb)
}

/// Spawns `exe <args> <child fds>` with stdout piped.
fn spawn(args: &[&str], setup: paths::Setup) -> Result<Child, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = Command::new(exe)
        .args(args)
        .args(setup.child_fds.iter().map(sys::raw))
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    drop(setup.child_fds);
    Ok(child)
}

/// Waits for a stage child; returns its stdout (errors if it failed).
fn collect(child: Child, what: &str) -> Result<String, String> {
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() {
        return Err(format!("{what} failed: {}", text.trim()));
    }
    Ok(text)
}

/// `pipe-src <path> <size> <n> <interval_ns> <fd>...`
pub fn src(args: &[String]) -> Result<(), String> {
    let [path, size, n, interval, f @ ..] = args else {
        return Err("pipe-src: bad arguments".into());
    };
    let path = Path::from_name(path).ok_or("unknown path")?;
    let (size, n, interval): (usize, u64, u64) = (
        parse(size, "size")?,
        parse(n, "n")?,
        parse(interval, "interval")?,
    );
    let mut p = Producer::open(path, size, fds(f)?).map_err(|e| e.to_string())?;
    let u0 = sys::usage();
    let start = sys::now_ns();
    for seq in 0..n {
        if interval > 0 {
            let target = start + seq * interval;
            let now = sys::now_ns();
            if target > now {
                std::thread::sleep(Duration::from_nanos(target - now));
            }
        }
        p.send(seq).map_err(|e| format!("src send {seq}: {e}"))?;
    }
    p.finish().map_err(|e| format!("src finish: {e}"))?;
    println!("{}", usage_line("src", &sys::usage().since(&u0)));
    Ok(())
}

/// `pipe-filter <path> <size> <n> <interval_ns> <fd>...` (fds: link to the
/// sink); spawns the source on a link of its own.
pub fn filter(args: &[String]) -> Result<(), String> {
    let [path_s, size_s, n_s, interval_s, f @ ..] = args else {
        return Err("pipe-filter: bad arguments".into());
    };
    let path = Path::from_name(path_s).ok_or("unknown path")?;
    let (size, n): (usize, u64) = (parse(size_s, "size")?, parse(n_s, "n")?);
    let mut setup = paths::setup(path, size).map_err(|e| e.to_string())?;
    // Subscribe before the source exists: a ring subscriber starts at the
    // newest record, so one opened late could miss records the source wrote
    // while it waits for credit (deadlock).
    let mut input =
        Consumer::open(path, size, std::mem::take(&mut setup.mine)).map_err(|e| e.to_string())?;
    let child = spawn(&["pipe-src", path_s, size_s, n_s, interval_s], setup)?;
    let mut out = Producer::open(path, size, fds(f)?).map_err(|e| e.to_string())?;
    let u0 = sys::usage();
    for seq in 0..n {
        let sent = input
            .recv(|frame, _| {
                out.send_with(seq, |o| {
                    filter_fn::filter(&frame[16..], &mut o[16..]);
                    o[..16].copy_from_slice(&frame[..16]);
                })
            })
            .map_err(|e| format!("filter recv {seq}: {e}"))?
            .ok_or_else(|| format!("filter: source ended at {seq}"))?;
        sent.map_err(|e| format!("filter send {seq}: {e}"))?;
    }
    out.finish().map_err(|e| format!("filter finish: {e}"))?;
    let u = sys::usage().since(&u0);
    let text = collect(child, "source")?;
    drop(input);
    print!("{text}");
    println!("{}", usage_line("filter", &u));
    Ok(())
}

/// `pipe-sink <path> <size> <n> <interval_ns>`: spawns filter (which spawns
/// the source); prints `pipe <frames> <secs> <p50_us> <p99_us> <max_us>`
/// and one `stage` line per process.
pub fn sink(args: &[String]) -> Result<(), String> {
    let [path_s, size_s, n_s, interval_s] = args else {
        return Err("pipe-sink: bad arguments".into());
    };
    let path = Path::from_name(path_s).ok_or("unknown path")?;
    let (size, n): (usize, u64) = (parse(size_s, "size")?, parse(n_s, "n")?);
    let mut setup = paths::setup(path, size).map_err(|e| e.to_string())?;
    let mut input =
        Consumer::open(path, size, std::mem::take(&mut setup.mine)).map_err(|e| e.to_string())?;
    let child = spawn(&["pipe-filter", path_s, size_s, n_s, interval_s], setup)?;
    let u0 = sys::usage();
    let mut lat = Vec::with_capacity(n as usize);
    let (mut first, mut last) = (0u64, 0u64);
    let mut hist = [0u64; 256];
    for want in 0..n {
        let (seq, stamp, ok) = input
            .recv(|frame, _| {
                for &b in &frame[16..] {
                    hist[b as usize] += 1;
                }
                let seq = u64::from_le_bytes(frame[..8].try_into().unwrap());
                let stamp = u64::from_le_bytes(frame[8..16].try_into().unwrap());
                let g = gain(seq as u8);
                let ok =
                    frame[16..].iter().step_by(4093).all(|&b| b == g) && frame.last() == Some(&g);
                (seq, stamp, ok)
            })
            .map_err(|e| format!("sink recv {want}: {e}"))?
            .ok_or_else(|| format!("sink: filter ended at {want}"))?;
        let done = sys::now_ns();
        if seq != want || !ok {
            return Err(format!("frame {want}: seq {seq} ok {ok}"));
        }
        if want == 0 {
            first = stamp;
        }
        lat.push(done.saturating_sub(stamp));
        last = done;
    }
    let u = sys::usage().since(&u0);
    let text = collect(child, "filter")?;
    drop(input);
    lat.sort_unstable();
    // The histogram keeps the summary work from being optimised away.
    eprintln!("histogram[255] {}", hist[255]);
    println!(
        "pipe {n} {} {} {} {}",
        (last - first) as f64 / 1e9,
        crate::percentile(&lat, 0.5) as f64 / 1e3,
        crate::percentile(&lat, 0.99) as f64 / 1e3,
        *lat.last().unwrap_or(&0) as f64 / 1e3
    );
    print!("{text}");
    println!("{}", usage_line("sink", &u));
    Ok(())
}

/// One pipeline run.
#[derive(Debug, Clone, Default)]
struct Run {
    frames: u64,
    secs: f64,
    p50_us: f64,
    p99_us: f64,
    max_us: f64,
    /// (stage, usage) for src, filter, sink.
    stages: Vec<(String, sys::Usage)>,
}

impl Run {
    fn parse(text: &str) -> Option<Run> {
        let mut r = Run::default();
        for l in text.lines() {
            let v: Vec<&str> = l.split(' ').collect();
            match v.as_slice() {
                ["pipe", f, s, p50, p99, max] => {
                    r.frames = f.parse().ok()?;
                    r.secs = s.parse().ok()?;
                    r.p50_us = p50.parse().ok()?;
                    r.p99_us = p99.parse().ok()?;
                    r.max_us = max.parse().ok()?;
                }
                ["stage", name, u, s, rss] => r.stages.push((
                    name.to_string(),
                    sys::Usage {
                        user_s: u.parse().ok()?,
                        sys_s: s.parse().ok()?,
                        maxrss_kb: rss.parse().ok()?,
                    },
                )),
                _ => {}
            }
        }
        (r.frames > 0 && r.stages.len() == 3).then_some(r)
    }

    fn fps(&self) -> f64 {
        self.frames as f64 / self.secs
    }

    /// CPU seconds of all three processes per frame, in ms.
    fn cpu_ms_per_frame(&self) -> f64 {
        self.stages.iter().map(|(_, u)| u.cpu_s()).sum::<f64>() / self.frames as f64 * 1e3
    }

    /// Average cores busy over the run (all three processes).
    fn cores(&self) -> f64 {
        self.stages.iter().map(|(_, u)| u.cpu_s()).sum::<f64>() / self.secs
    }

    fn json(&self) -> String {
        let mut st = String::new();
        for (i, (name, u)) in self.stages.iter().enumerate() {
            let _ = write!(
                st,
                "{}\"{name}\": {{\"user_s\": {:.4}, \"sys_s\": {:.4}, \"maxrss_kb\": {}}}",
                if i > 0 { ", " } else { "" },
                u.user_s,
                u.sys_s,
                u.maxrss_kb
            );
        }
        format!(
            "{{\"frames\": {}, \"secs\": {:.4}, \"fps\": {:.2}, \"p50_us\": {:.1}, \"p99_us\": {:.1}, \
             \"max_us\": {:.1}, \"cpu_ms_per_frame\": {:.3}, \"cores\": {:.3}, \"stages\": {{{st}}}}}",
            self.frames,
            self.secs,
            self.fps(),
            self.p50_us,
            self.p99_us,
            self.max_us,
            self.cpu_ms_per_frame(),
            self.cores()
        )
    }
}

/// `pipeline ...`: runs every path at every rate, prints a table, writes JSON.
pub fn run(args: &[String]) -> Result<(), String> {
    let mut paths_v = DEFAULT_PATHS.to_vec();
    let (mut frames, mut reps, mut size) = (300u64, 3usize, FRAME_1080P);
    let mut rates = vec![0u32, 30];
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
            "--frames" => frames = parse(&v()?, "frames")?,
            "--reps" => reps = parse(&v()?, "reps")?,
            "--size" => size = parse(&v()?, "size")?,
            "--fps" => {
                rates = v()?
                    .split(',')
                    .map(|r| parse(r, "fps"))
                    .collect::<Result<_, _>>()?
            }
            "--out" => out = Some(v()?),
            "--quick" => quick = true,
            _ => return Err(format!("pipeline: unknown argument {a}")),
        }
    }
    if quick {
        frames = frames.min(60);
        reps = reps.min(1);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut table = String::new();
    let mut points = Vec::new();
    let _ = writeln!(
        table,
        "{:<20} {:>5} {:>8} {:>9} {:>9} {:>9} {:>7}",
        "path", "fps", "got fps", "p50 ms", "p99 ms", "cpu ms/f", "cores"
    );
    for &path in &paths_v {
        for &rate in &rates {
            // At a fixed rate, 10 s of frames at most (5 s quick).
            let n = if rate == 0 {
                frames
            } else {
                frames.min(u64::from(rate) * if quick { 5 } else { 10 })
            };
            let interval = if rate == 0 {
                0
            } else {
                1_000_000_000 / u64::from(rate)
            };
            let mut runs = Vec::new();
            let mut failure = None;
            for rep in 0..=reps {
                let o = Command::new(&exe)
                    .args(["pipe-sink", path.name(), &size.to_string(), &n.to_string()])
                    .arg(interval.to_string())
                    .stderr(Stdio::piped())
                    .output()
                    .map_err(|e| e.to_string())?;
                let text = String::from_utf8_lossy(&o.stdout);
                match Run::parse(&text) {
                    Some(r) if o.status.success() => {
                        if rep > 0 {
                            runs.push(r)
                        }
                    }
                    _ => {
                        let err = String::from_utf8_lossy(&o.stderr);
                        failure = Some(err.lines().last().unwrap_or("no output").to_string());
                        break;
                    }
                }
            }
            let rate_s = if rate == 0 {
                "max".to_string()
            } else {
                rate.to_string()
            };
            if let Some(f) = failure {
                let _ = writeln!(table, "{:<20} {rate_s:>5} failed: {f}", path.name());
                points.push(format!(
                    "{{\"path\": \"{}\", \"fps_target\": \"{rate_s}\", \"status\": \"failed\", \"error\": \"{}\"}}",
                    path.name(),
                    crate::esc(&f)
                ));
                continue;
            }
            let med = |f: fn(&Run) -> f64| crate::median(runs.iter().map(f).collect());
            let _ = writeln!(
                table,
                "{:<20} {rate_s:>5} {:>8.1} {:>9.2} {:>9.2} {:>9.2} {:>7.2}",
                path.name(),
                med(Run::fps),
                med(|r| r.p50_us) / 1e3,
                med(|r| r.p99_us) / 1e3,
                med(Run::cpu_ms_per_frame),
                med(Run::cores)
            );
            points.push(format!(
                "{{\"path\": \"{}\", \"copies_per_link\": \"{}\", \"fps_target\": \"{rate_s}\", \"status\": \"ok\", \
                 \"median\": {{\"fps\": {:.2}, \"p50_us\": {:.1}, \"p99_us\": {:.1}, \"cpu_ms_per_frame\": {:.3}, \"cores\": {:.3}}}, \
                 \"runs\": [{}]}}",
                path.name(),
                path.copies(),
                med(Run::fps),
                med(|r| r.p50_us),
                med(|r| r.p99_us),
                med(Run::cpu_ms_per_frame),
                med(Run::cores),
                runs.iter().map(Run::json).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    print!("{table}");
    if let Some(out) = out {
        let json = format!(
            "{{\"bench\": \"media-pipeline\", \"machine\": {}, \"frame_bytes\": {size}, \"frames_max_mode\": {frames}, \
             \"reps\": {reps}, \"quick\": {quick},\n \"workload\": \"source fills a frame -> filter (gain 1.5, native) -> sink (256-bin histogram of every byte, sampled check); three processes; lossless (credit flow control on memfd paths); latency = source stamp to summary done; median of reps after 1 warm-up\",\n \
             \"note\": \"ring paths use the core ring directly (memfds), not serveslotd manifests (64 KiB record limit until E-1); shm-inplace reads slots in place, which the SDK cannot yet (E-2)\",\n \
             \"socket_buffers\": \"{}\",\n \
             \"points\": [\n  {}\n ]}}\n",
            crate::machine_json(),
            crate::sys::sockbuf().map_or("default".to_string(), |n| format!("{n} bytes")),
            points.join(",\n  ")
        );
        std::fs::write(&out, json).map_err(|e| e.to_string())?;
        println!("wrote {out}");
    }
    Ok(())
}
