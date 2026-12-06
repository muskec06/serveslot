//! IPC benchmark: producer process -> consumer process, fixed-size records,
//! over standard IPC and over the shared-memory ring.
//!
//! `serveslot-bench [--quick] [--reps N] [--paths a,b] [--sizes 4k,1m] [--out f.json]`
//! prints a table; `--out` writes the JSON (machine info + every sample).
//! Each measurement runs in a fresh consumer process that spawns its own
//! producer, so CPU time and peak RSS belong to that run alone.

#[cfg(windows)]
mod afunix;
mod fanout;
mod filter_fn;
mod grpc;
mod paths;
#[cfg(unix)]
mod pipeline;
#[cfg(unix)]
mod plugin;
mod sys;
mod wasm;

use std::fmt::Write as _;
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use paths::{Consumer, Path, Producer};

const SIZES: [usize; 4] = [4 << 10, 64 << 10, 1 << 20, 4 << 20];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Producer sends as fast as flow control allows.
    Max,
    /// Producer paced to a fixed rate (see `rate`).
    Fixed,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Max => "max",
            Mode::Fixed => "fixed",
        }
    }
}

/// Fixed-rate records/s: 200 MB/s, at most 10 000 records/s.
fn rate(size: usize) -> u64 {
    (200_000_000 / size as u64).min(10_000)
}

/// (records, interval_ns) of one run.
fn plan(mode: Mode, size: usize, quick: bool) -> (u64, u64) {
    match mode {
        Mode::Max => {
            let n = ((512u64 << 20) / size as u64).clamp(200, 100_000);
            (if quick { (n / 8).max(50) } else { n }, 0)
        }
        Mode::Fixed => {
            let r = rate(size);
            let n = if quick { r / 5 } else { r };
            (n.max(20), 1_000_000_000 / r)
        }
    }
}

fn parse_size(s: &str) -> Option<usize> {
    let s = s.to_ascii_lowercase();
    let (num, mul) = match s.chars().last()? {
        'k' => (&s[..s.len() - 1], 1 << 10),
        'm' => (&s[..s.len() - 1], 1 << 20),
        _ => (&s[..], 1),
    };
    num.parse::<usize>().ok().map(|n| n * mul)
}

fn size_name(size: usize) -> String {
    if size >= 1 << 20 {
        format!("{}M", size >> 20)
    } else {
        format!("{}K", size >> 10)
    }
}

/// One run, as measured by the consumer process.
#[derive(Debug, Clone, Default)]
struct Sample {
    records: u64,
    secs: f64,
    p50_us: f64,
    p99_us: f64,
    max_us: f64,
    prod: sys::Usage,
    cons: sys::Usage,
}

impl Sample {
    fn mb_s(&self, size: usize) -> f64 {
        self.records as f64 * size as f64 / self.secs / 1e6
    }

    fn rec_s(&self) -> f64 {
        self.records as f64 / self.secs
    }

    /// CPU seconds (both sides) per GB moved.
    fn cpu_per_gb(&self, size: usize) -> f64 {
        (self.prod.cpu_s() + self.cons.cpu_s()) / (self.records as f64 * size as f64 / 1e9)
    }

    fn to_line(&self) -> String {
        format!(
            "sample {} {} {} {} {} {} {} {} {} {} {}",
            self.records,
            self.secs,
            self.p50_us,
            self.p99_us,
            self.max_us,
            self.prod.user_s,
            self.prod.sys_s,
            self.prod.maxrss_kb,
            self.cons.user_s,
            self.cons.sys_s,
            self.cons.maxrss_kb
        )
    }

    fn from_line(line: &str) -> Option<Sample> {
        let v: Vec<f64> = line
            .strip_prefix("sample ")?
            .split(' ')
            .map(|x| x.parse().ok())
            .collect::<Option<_>>()?;
        if v.len() != 11 {
            return None;
        }
        let u = |a: usize| sys::Usage {
            user_s: v[a],
            sys_s: v[a + 1],
            maxrss_kb: v[a + 2] as u64,
        };
        Some(Sample {
            records: v[0] as u64,
            secs: v[1],
            p50_us: v[2],
            p99_us: v[3],
            max_us: v[4],
            prod: u(5),
            cons: u(8),
        })
    }
}

fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// `produce <path> <size> <n> <interval_ns> <fd>...`: prints `usage u s rss`
/// or `unsupported <why>`.
fn produce(args: &[String]) -> Result<(), String> {
    let [path, size, n, interval, fds @ ..] = args else {
        return Err("produce: bad arguments".into());
    };
    let path = Path::from_name(path).ok_or("unknown path")?;
    let size: usize = size.parse().map_err(|_| "bad size")?;
    let n: u64 = n.parse().map_err(|_| "bad n")?;
    let interval: u64 = interval.parse().map_err(|_| "bad interval")?;
    let mut p = if path.addressed() {
        let addr = fds.first().ok_or("no address")?;
        open_addressed(path, size, addr)
    } else {
        let fds = fds
            .iter()
            .map(|f| sys::take(f))
            .collect::<std::io::Result<Vec<_>>>()
            .map_err(|e| e.to_string())?;
        Producer::open(path, size, fds)
    }
    .map_err(|e| e.to_string())?;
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
        if let Err(e) = p.send(seq) {
            if paths::unsupported(&e) {
                println!("unsupported {e}");
                return Ok(());
            }
            return Err(format!("send {seq}: {e}"));
        }
    }
    p.finish().map_err(|e| format!("finish: {e}"))?;
    let u = sys::usage().since(&u0);
    println!("usage {} {} {}", u.user_s, u.sys_s, u.maxrss_kb);
    Ok(())
}

#[cfg(windows)]
fn open_addressed(path: Path, size: usize, addr: &str) -> std::io::Result<Producer> {
    Producer::connect(path, size, addr)
}

#[cfg(unix)]
fn open_addressed(_path: Path, _size: usize, _addr: &str) -> std::io::Result<Producer> {
    Err(std::io::Error::other("no addressed paths on Unix"))
}

/// `consume <path> <size> <n> <interval_ns>`: spawns the producer, receives
/// everything, prints `sample ...` or `unsupported <why>`.
fn consume(args: &[String]) -> Result<(), String> {
    let [path_s, size_s, n_s, interval_s] = args else {
        return Err("consume: bad arguments".into());
    };
    let path = Path::from_name(path_s).ok_or("unknown path")?;
    let size: usize = size_s.parse().map_err(|_| "bad size")?;
    let n: u64 = n_s.parse().map_err(|_| "bad n")?;
    let setup = paths::setup(path, size).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    let mut c = match setup.listener {
        Some(l) => Consumer::listening(path, size, l),
        None => Consumer::open(path, size, setup.mine).map_err(|e| e.to_string())?,
    };
    #[cfg(unix)]
    let mut c = Consumer::open(path, size, setup.mine).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let child = Command::new(exe)
        .args(["produce", path_s, size_s, n_s, interval_s])
        .args(setup.addr.iter().cloned())
        .args(setup.child_fds.iter().map(sys::raw))
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    sys::bind_child(&child);
    drop(setup.child_fds);

    // SERVESLOT_BENCH_WORK=filter: the consumer also runs the WASM comparison's
    // filter on every record (a native plugin stage, faz-0/03b).
    let work_filter = std::env::var("SERVESLOT_BENCH_WORK").as_deref() == Ok("filter");
    let mut filtered = vec![0u8; if work_filter { size } else { 0 }];
    let u0 = sys::usage();
    let mut lat = Vec::with_capacity(n as usize);
    let (mut first, mut last, mut sum) = (0u64, 0u64, 0u64);
    let mut got = 0u64;
    let mut err = None;
    while got < n {
        match c.recv(|b, t| {
            let seen = paths::inspect(b);
            if work_filter {
                filter_fn::filter(b, &mut filtered);
            }
            (seen, t)
        }) {
            Ok(Some((s, t))) => {
                if s.seq != got || !s.ok {
                    err = Some(format!("record {got}: seq {} ok {}", s.seq, s.ok));
                    break;
                }
                if got == 0 {
                    first = s.stamp;
                }
                lat.push(t.saturating_sub(s.stamp));
                sum = sum.wrapping_add(s.sum);
                last = t;
                got += 1;
            }
            Ok(None) => break,
            Err(e) => {
                err = Some(e.to_string());
                break;
            }
        }
    }
    let cons = sys::usage().since(&u0);
    // Keep our end open until the producer is done (a gRPC stream ends with
    // the server's reply).
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    drop(c);
    let text = String::from_utf8_lossy(&out.stdout);
    if let Some(why) = text.lines().find_map(|l| l.strip_prefix("unsupported ")) {
        println!("unsupported {why}");
        return Ok(());
    }
    if let Some(e) = err {
        return Err(e);
    }
    if got < n {
        return Err(format!("received {got} of {n}; producer: {}", text.trim()));
    }
    let prod = text
        .lines()
        .find_map(|l| {
            let v: Vec<f64> = l
                .strip_prefix("usage ")?
                .split(' ')
                .filter_map(|x| x.parse().ok())
                .collect();
            (v.len() == 3).then(|| sys::Usage {
                user_s: v[0],
                sys_s: v[1],
                maxrss_kb: v[2] as u64,
            })
        })
        .ok_or("no producer usage")?;
    lat.sort_unstable();
    let s = Sample {
        records: got,
        secs: (last - first) as f64 / 1e9,
        p50_us: percentile(&lat, 0.5) as f64 / 1e3,
        p99_us: percentile(&lat, 0.99) as f64 / 1e3,
        max_us: *lat.last().unwrap_or(&0) as f64 / 1e3,
        prod,
        cons,
    };
    // `sum` keeps the checksum work from being optimised away.
    eprintln!("checksum {sum:x}");
    println!("{}", s.to_line());
    Ok(())
}

enum Outcome {
    Samples(Vec<Sample>),
    Unsupported(String),
    Failed(String),
}

fn run_point(path: Path, size: usize, mode: Mode, reps: usize, quick: bool) -> Outcome {
    let (n, interval) = plan(mode, size, quick);
    let exe = std::env::current_exe().expect("current exe");
    let mut samples = Vec::new();
    // Rep 0 is a warm-up and is not kept.
    for rep in 0..=reps {
        let out = Command::new(&exe)
            .args(["consume", path.name(), &size.to_string(), &n.to_string()])
            .arg(interval.to_string())
            .stderr(Stdio::piped())
            .output();
        let out = match out {
            Ok(o) => o,
            Err(e) => return Outcome::Failed(e.to_string()),
        };
        let text = String::from_utf8_lossy(&out.stdout);
        if let Some(why) = text.lines().find_map(|l| l.strip_prefix("unsupported ")) {
            return Outcome::Unsupported(why.to_string());
        }
        match text.lines().find_map(Sample::from_line) {
            Some(s) if out.status.success() => {
                if rep > 0 {
                    samples.push(s)
                }
            }
            _ => {
                let err = String::from_utf8_lossy(&out.stderr);
                return Outcome::Failed(err.lines().last().unwrap_or("no output").to_string());
            }
        }
    }
    Outcome::Samples(samples)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn read(path: &str) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(target_os = "macos")]
fn machine_json() -> String {
    let sysctl = |k: &str| {
        Command::new("sysctl")
            .args(["-n", k])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    let rustc = Command::new("rustc")
        .arg("-V")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    format!(
        "{{\"arch\": \"{}\", \"cpu\": \"{}\", \"cpus\": {}, \"mem\": \"{} bytes\", \"kernel\": \"Darwin {}\", \
         \"os\": \"macOS {}\", \"virtualized\": {}, \"rustc\": \"{}\"}}",
        std::env::consts::ARCH,
        esc(&sysctl("machdep.cpu.brand_string")),
        sysctl("hw.ncpu").parse::<u32>().unwrap_or(0),
        esc(&sysctl("hw.memsize")),
        esc(&sysctl("kern.osrelease")),
        esc(&sysctl("kern.osproductversion")),
        sysctl("kern.hv_vmm_present") == "1",
        esc(&rustc),
    )
}

#[cfg(windows)]
fn machine_json() -> String {
    let run = |cmd: &str, args: &[&str]| {
        Command::new(cmd)
            .args(args)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    let cpu = run(
        "reg",
        &[
            "query",
            r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "/v",
            "ProcessorNameString",
        ],
    );
    let cpu = cpu
        .lines()
        .find_map(|l| l.split("REG_SZ").nth(1))
        .unwrap_or("")
        .trim()
        .to_string();
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    format!(
        "{{\"arch\": \"{}\", \"cpu\": \"{}\", \"cpus\": {}, \"os\": \"{}\", \"image\": \"{} {}\", \
         \"virtualized\": true, \"rustc\": \"{}\"}}",
        std::env::consts::ARCH,
        esc(&cpu),
        std::thread::available_parallelism().map_or(0, |n| n.get()),
        esc(&run("cmd", &["/c", "ver"])),
        esc(&env("ImageOS")),
        esc(&env("ImageVersion")),
        esc(&run("rustc", &["-V"])),
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
fn machine_json() -> String {
    let cpuinfo = read("/proc/cpuinfo");
    let field = |k: &str| {
        cpuinfo
            .lines()
            .find(|l| l.starts_with(k))
            .and_then(|l| l.split(':').nth(1))
            .unwrap_or("")
            .trim()
            .to_string()
    };
    let cpus = cpuinfo
        .lines()
        .filter(|l| l.starts_with("processor"))
        .count();
    let mem = read("/proc/meminfo")
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    let virt = field("flags").split(' ').any(|f| f == "hypervisor");
    let rustc = Command::new("rustc")
        .arg("-V")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    format!(
        "{{\"arch\": \"{}\", \"cpu\": \"{}\", \"cpus\": {cpus}, \"mem\": \"{}\", \"kernel\": \"{}\", \
         \"virtualized\": {virt}, \"rustc\": \"{}\", \"wmem_default\": \"{}\", \"wmem_max\": \"{}\", \
         \"pipe_max_size\": \"{}\"}}",
        std::env::consts::ARCH,
        esc(&field("model name")),
        esc(&mem),
        esc(&read("/proc/sys/kernel/osrelease")),
        esc(&rustc),
        read("/proc/sys/net/core/wmem_default"),
        read("/proc/sys/net/core/wmem_max"),
        read("/proc/sys/fs/pipe-max-size"),
    )
}

/// `wasm [--guests DIR] [--native-only] [--quick] [--reps N] [--sizes ..] [--out f.json]`.
fn wasm_cmd(args: &[String]) -> Result<(), String> {
    let mut guests = None;
    let mut native_only = false;
    let mut quick = false;
    let mut reps = 5;
    let mut out = None;
    let mut sizes: Vec<usize> = SIZES.to_vec();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--guests" => guests = it.next().cloned(),
            "--native-only" => native_only = true,
            "--quick" => quick = true,
            "--reps" => reps = it.next().and_then(|v| v.parse().ok()).unwrap_or(reps),
            "--out" => out = it.next().cloned(),
            "--sizes" => {
                sizes = it
                    .next()
                    .map(|v| v.split(',').filter_map(parse_size).collect())
                    .unwrap_or(sizes)
            }
            _ => return Err(format!("wasm: unknown argument {a}")),
        }
    }
    if quick {
        reps = reps.min(2);
    }
    let (g, source) = match guests {
        Some(d) => (
            wasm::Guests::load(std::path::Path::new(&d))?,
            "rust guests (wasm32, simd128)",
        ),
        None => {
            // wasmtime's `wat` feature accepts the text format directly.
            let wat = wasm::TEST_WAT.as_bytes().to_vec();
            // Without --guests only the plumbing is checked: Extism gets the
            // raw module too and its calls are skipped.
            (
                wasm::Guests {
                    raw: wat,
                    extism: Vec::new(),
                },
                "hand-written WAT (test only)",
            )
        }
    };
    std::env::set_var("SERVESLOT_BENCH_WORK", "filter");
    println!(
        "{:<24} {:>4} {:>12} {:>9}",
        "variant", "size", "ns/record", "MB/s"
    );
    let mut rows = Vec::new();
    for &size in &sizes {
        let n = wasm::calls(size, quick);
        let mut res = wasm::in_process(&g, size, n, reps, native_only)?;
        let procs: &[Path] = if native_only {
            &[]
        } else {
            // Windows has no in-place experiment: the SDK's lossless topic
            // reads in place too.
            &[
                if cfg!(windows) {
                    Path::RingLossless
                } else {
                    Path::ShmInplace
                },
                Path::Ring,
            ]
        };
        for &path in procs {
            let name = match path {
                Path::ShmInplace => "serveslot-process-shm-inplace",
                Path::RingLossless => "serveslot-process-lossless",
                _ => "serveslot-process-ring",
            };
            match run_point(path, size, Mode::Max, reps, quick) {
                Outcome::Samples(s) => {
                    let ns: Vec<f64> = s.iter().map(|x| 1e9 / x.rec_s()).collect();
                    let lo = ns.iter().cloned().fold(f64::MAX, f64::min);
                    let hi = ns.iter().cloned().fold(0.0, f64::max);
                    res.push((name, (median(ns), lo, hi)));
                }
                Outcome::Unsupported(w) | Outcome::Failed(w) => return Err(format!("{name}: {w}")),
            }
        }
        for (name, ns) in res {
            println!(
                "{name:<24} {:>4} {:>12.0} {:>9.0}",
                size_name(size),
                ns.0,
                size as f64 / ns.0 * 1e3
            );
            let note = if name.starts_with("serveslot-process") {
                "separate process, producer fills + consumer checksum + filter; pipelined (2 cores), 1/throughput"
            } else {
                "in-process, one thread, wall time per call"
            };
            rows.push(wasm::row_json(size, name, ns, note));
        }
    }
    if let Some(file) = out {
        let json = format!(
            "{{\n\"bench\": \"wasm\",\n\"version\": \"{}\",\n\"quick\": {quick},\n\"reps\": {reps},\n\"warmup_reps\": 1,\n\
             \"guest\": \"{source}\",\n\"work\": \"out[i] = min(255, in[i]*3/2) over the record (src/filter_fn.rs, same source native and wasm)\",\n\
             \"settings\": \"wasmtime 49 default config (Cranelift); Extism 1.41 (wasmtime 49) without WASI; native built for {}, wasm with simd128\",\n\
             \"machine\": {},\n\"rows\": [\n{}\n]\n}}\n",
            env!("CARGO_PKG_VERSION"),
            native_build(),
            machine_json(),
            rows.join(",\n")
        );
        std::fs::write(&file, json).map_err(|e| format!("write {file}: {e}"))?;
        println!("wrote {file}");
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(
        args.first().map(String::as_str),
        Some("produce" | "pipe-src" | "pipe-filter" | "fanout-cons")
    ) {
        sys::die_with_parent();
    }
    let internal = match args.first().map(String::as_str) {
        Some("produce") => Some(produce(&args[1..])),
        Some("consume") => Some(consume(&args[1..])),
        Some(cmd) => other_cmd(cmd, &args[1..]),
        _ => None,
    };
    if let Some(r) = internal {
        return match r {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        };
    }

    let mut quick = false;
    let mut max_only = false;
    let mut reps = 5;
    let mut out = None;
    let mut paths: Vec<Path> = paths::ALL.into_iter().filter(|p| p.supported()).collect();
    let mut sizes: Vec<usize> = SIZES.to_vec();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--quick" => quick = true,
            "--max-only" => max_only = true,
            "--reps" => reps = it.next().and_then(|v| v.parse().ok()).unwrap_or(reps),
            "--out" => out = it.next().cloned(),
            "--paths" => {
                paths = it
                    .next()
                    .map(|v| v.split(',').filter_map(Path::from_name).collect())
                    .unwrap_or(paths)
            }
            "--sizes" => {
                sizes = it
                    .next()
                    .map(|v| v.split(',').filter_map(parse_size).collect())
                    .unwrap_or(sizes)
            }
            _ => {
                eprintln!(
                    "usage: serveslot-bench [--quick] [--max-only] [--reps N] [--paths a,b] [--sizes 4k,1m] [--out f.json]\npaths: {}",
                    paths::ALL.into_iter().chain(paths::GRPC).map(Path::name).collect::<Vec<_>>().join(",")
                );
                return ExitCode::from(2);
            }
        }
    }
    if quick {
        reps = reps.min(2);
    }

    println!(
        "{:<19} {:>4} {:>5} {:>9} {:>9} {:>8} {:>8} {:>8} {:>8} {:>8}",
        "path",
        "size",
        "mode",
        "MB/s",
        "rec/s",
        "p50 us",
        "p99 us",
        "cpu s/GB",
        "prodRSS",
        "consRSS"
    );
    let mut points = Vec::new();
    let mut failed = false;
    for &size in &sizes {
        let modes: &[Mode] = if max_only {
            &[Mode::Max]
        } else {
            &[Mode::Max, Mode::Fixed]
        };
        for &mode in modes {
            for &path in &paths {
                let o = run_point(path, size, mode, reps, quick);
                let head = format!(
                    "{:<19} {:>4} {:>5}",
                    path.name(),
                    size_name(size),
                    mode.name()
                );
                let mut j = format!(
                    "{{\"path\": \"{}\", \"copies\": \"{}\", \"size\": {size}, \"mode\": \"{}\", ",
                    path.name(),
                    path.copies(),
                    mode.name()
                );
                match &o {
                    Outcome::Samples(s) => {
                        let m = |f: &dyn Fn(&Sample) -> f64| median(s.iter().map(f).collect());
                        let mbs: Vec<f64> = s.iter().map(|x| x.mb_s(size)).collect();
                        let (lo, hi) = mbs
                            .iter()
                            .fold((f64::MAX, 0f64), |(a, b), &x| (a.min(x), b.max(x)));
                        println!(
                            "{head} {:>9.0} {:>9.0} {:>8.1} {:>8.1} {:>8.3} {:>7}K {:>7}K",
                            m(&|x| x.mb_s(size)),
                            m(&|x| x.rec_s()),
                            m(&|x| x.p50_us),
                            m(&|x| x.p99_us),
                            m(&|x| x.cpu_per_gb(size)),
                            m(&|x| x.prod.maxrss_kb as f64),
                            m(&|x| x.cons.maxrss_kb as f64),
                        );
                        let _ = write!(
                            j,
                            "\"status\": \"ok\", \"median\": {{\"mb_s\": {:.1}, \"mb_s_min\": {lo:.1}, \"mb_s_max\": {hi:.1}, \
                             \"rec_s\": {:.1}, \"p50_us\": {:.2}, \"p99_us\": {:.2}, \"max_us\": {:.2}, \
                             \"prod_cpu_s\": {:.4}, \"cons_cpu_s\": {:.4}, \"cpu_s_per_gb\": {:.4}, \
                             \"prod_maxrss_kb\": {:.0}, \"cons_maxrss_kb\": {:.0}}}, \"samples\": [",
                            m(&|x| x.mb_s(size)),
                            m(&|x| x.rec_s()),
                            m(&|x| x.p50_us),
                            m(&|x| x.p99_us),
                            m(&|x| x.max_us),
                            m(&|x| x.prod.cpu_s()),
                            m(&|x| x.cons.cpu_s()),
                            m(&|x| x.cpu_per_gb(size)),
                            m(&|x| x.prod.maxrss_kb as f64),
                            m(&|x| x.cons.maxrss_kb as f64),
                        );
                        let items: Vec<String> = s
                            .iter()
                            .map(|x| {
                                format!(
                                    "{{\"records\": {}, \"secs\": {:.6}, \"mb_s\": {:.1}, \"p50_us\": {:.2}, \"p99_us\": {:.2}, \
                                     \"prod_user_s\": {:.4}, \"prod_sys_s\": {:.4}, \"cons_user_s\": {:.4}, \"cons_sys_s\": {:.4}}}",
                                    x.records, x.secs, x.mb_s(size), x.p50_us, x.p99_us,
                                    x.prod.user_s, x.prod.sys_s, x.cons.user_s, x.cons.sys_s
                                )
                            })
                            .collect();
                        j.push_str(&items.join(", "));
                        j.push_str("]}");
                    }
                    Outcome::Unsupported(why) => {
                        println!("{head} unsupported: {why}");
                        let _ = write!(
                            j,
                            "\"status\": \"unsupported\", \"why\": \"{}\"}}",
                            esc(why)
                        );
                    }
                    Outcome::Failed(why) => {
                        failed = true;
                        println!("{head} FAILED: {why}");
                        let _ = write!(j, "\"status\": \"failed\", \"why\": \"{}\"}}", esc(why));
                    }
                }
                points.push(j);
            }
        }
    }
    if let Some(file) = out {
        let json = format!(
            "{{\n\"bench\": \"ipc\",\n\"version\": \"{}\",\n\"quick\": {quick},\n\"reps\": {reps},\n\"warmup_reps\": 1,\n\
             \"fixed_rate\": \"min(200 MB/s, 10000 rec/s)\",\n\
             \"settings\": \"{}; rings sized as the runtime does (layout::default_capacity); \
             ring paths use credit flow control (lossless), the lossy ring itself has none\",\n\
             \"machine\": {},\n\"points\": [\n{}\n]\n}}\n",
            env!("CARGO_PKG_VERSION"),
            transport_settings(),
            machine_json(),
            points.join(",\n")
        );
        if let Err(e) = std::fs::write(&file, json) {
            eprintln!("write {file}: {e}");
            return ExitCode::FAILURE;
        }
        println!("wrote {file}");
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The commands of the other benchmarks (the media pipeline: Unix for now).
fn other_cmd(cmd: &str, args: &[String]) -> Option<Result<(), String>> {
    Some(match cmd {
        "wasm" => wasm_cmd(args),
        #[cfg(unix)]
        "pipeline" => pipeline::run(args),
        "fanout" => fanout::run(args),
        "fanout-run" => fanout::run_one(args),
        "fanout-cons" => fanout::cons(args),
        #[cfg(unix)]
        "pipe-sink" => pipeline::sink(args),
        #[cfg(unix)]
        "pipe-filter" => pipeline::filter(args),
        #[cfg(unix)]
        "pipe-src" => pipeline::src(args),
        #[cfg(unix)]
        "plugin-src" => plugin::src(args),
        #[cfg(unix)]
        "plugin-filter" => plugin::filter(args),
        #[cfg(unix)]
        "plugin-sink" => plugin::sink(args),
        _ => return None,
    })
}

/// Buffer settings of the standard transports, for the result file.
#[cfg(unix)]
fn transport_settings() -> String {
    format!(
        "{} socket buffers and 64 KiB pipe",
        sys::sockbuf().map_or("default".to_string(), |n| format!("{n}-byte"))
    )
}

#[cfg(windows)]
fn transport_settings() -> String {
    match sys::sockbuf() {
        None => format!(
            "default socket buffers (AF_UNIX; TCP loopback with TCP_NODELAY, gRPC over it), \
             {} KiB named pipe buffers; rings wake through events (D-036)",
            sys::PIPE_DEFAULT_BUF >> 10
        ),
        Some(n) => format!(
            "{n}-byte socket buffers (AF_UNIX, TCP loopback with TCP_NODELAY; gRPC keeps its own) \
             and {n}-byte named pipe buffers; rings wake through events (D-036)"
        ),
    }
}

/// The instruction set the native rows were compiled for (from the build's
/// target features), for the result file.
fn native_build() -> &'static str {
    if cfg!(target_arch = "x86_64") {
        if cfg!(target_feature = "avx2") {
            "x86_64 with AVX2 (target-cpu=native)"
        } else {
            "x86_64 baseline (SSE2)"
        }
    } else if cfg!(target_arch = "aarch64") {
        if cfg!(target_feature = "dotprod") {
            "aarch64 at Apple M1 level (NEON, dotprod; the default CPU of aarch64-apple-darwin)"
        } else {
            "aarch64 baseline (NEON)"
        }
    } else {
        "the target's baseline"
    }
}
