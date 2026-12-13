//! Zero-copy baseline (faz-9/01): the cost of moving large records through
//! each SDK, against a Unix socket. Ignored by default (it takes minutes);
//! scripts/zero_copy_bench.py runs it in release mode and writes the JSON.
//!
//! Every case runs a publisher and a subscriber plugin under the runtime on
//! a lossless topic (no record lost, the slower side sets the pace), or two
//! processes on a Unix stream socket. Paths: Rust copy (`send`/`recv`), Rust
//! in place (`send_with`/`recv_with`), C copy (`ssp_send`/`ssp_recv`),
//! Python copy (`send`/`recv`, transport only), socket (Rust, write/read);
//! Python touch (faz-9/06b): producer writes, consumer CRC-32s every byte,
//! on the ring (copy / borrow) and on a Python Unix socket.
//! Output: one JSON object per case in $SERVESLOT_ZC_OUT.
#![cfg(target_os = "linux")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serveslot_core::manifest::{self, Loaded};
use serveslot_core::supervisor::{Config, RunAs, Supervisor};

const TESTEE: &str = env!("CARGO_BIN_EXE_serveslot-testee");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const BENCH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/bench");
const CAPACITY: u32 = 8;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("serveslot-zc-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// Bytes moved per case: enough for about a second on a CI runner.
fn records(size: usize) -> u64 {
    let total: u64 = std::env::var("SERVESLOT_ZC_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(2 << 30);
    (total / size as u64).max(16)
}

fn plugin(
    dir: &Path,
    name: &str,
    exec: &str,
    args: &[String],
    section: &str,
    size: usize,
) -> Loaded {
    let pdir = dir.join("plugins").join(name);
    fs::create_dir_all(&pdir).unwrap();
    let args: Vec<String> = args.iter().map(|a| format!("{a:?}")).collect();
    let text = format!(
        "name = {name:?}\nversion = \"1\"\nexec = {exec:?}\nargs = [{}]\n\
         [[{section}]]\ntopic = \"z\"\nrecord_size = {size}\ncapacity = {CAPACITY}\nlossless = true\n",
        args.join(", ")
    );
    if exec == "zc.py" {
        fs::copy(
            Path::new(ROOT).join("sdk/python/serveslot_plugin.py"),
            pdir.join("serveslot_plugin.py"),
        )
        .unwrap();
        fs::copy(Path::new(BENCH).join("zc.py"), pdir.join("zc.py")).unwrap();
    }
    let file = pdir.join("slot.toml");
    fs::write(&file, &text).unwrap();
    Loaded {
        manifest: manifest::parse(&file, &text).unwrap(),
        file,
    }
}

/// `key=value` fields of a `zc ...` line.
fn fields(line: &str) -> Vec<(String, String)> {
    line.split_whitespace()
        .filter_map(|w| w.split_once('='))
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn get<'a>(f: &'a [(String, String)], k: &str) -> &'a str {
    f.iter()
        .find(|(x, _)| x == k)
        .map_or("", |(_, v)| v.as_str())
}

/// One case's JSON: wall time and throughput as the subscriber saw them,
/// CPU of both sides.
fn result(path: &str, size: usize, n: u64, publ: &str, sub: &str) -> String {
    let (p, s) = (fields(publ), fields(sub));
    let secs: f64 = get(&s, "secs").parse().unwrap_or(0.0);
    let cpu = |f: &[(String, String)]| get(f, "cpu_ms").parse::<f64>().ok();
    let total_cpu = cpu(&p).zip(cpu(&s)).map(|(a, b)| a + b);
    let mbps = if secs > 0.0 {
        size as f64 * n as f64 / secs / 1e6
    } else {
        0.0
    };
    let us_per =
        |ms: Option<f64>| ms.map_or("null".into(), |m| format!("{:.2}", m * 1000.0 / n as f64));
    format!(
        "{{\"path\": {path:?}, \"size\": {size}, \"records\": {n}, \"secs\": {secs:.4}, \"mb_per_s\": {mbps:.1}, \
         \"records_per_s\": {:.1}, \"cpu_us_per_record\": {{\"publisher\": {}, \"subscriber\": {}, \"total\": {}}}, \
         \"publisher_line\": {publ:?}, \"subscriber_line\": {sub:?}}}",
        if secs > 0.0 { n as f64 / secs } else { 0.0 },
        us_per(cpu(&p)),
        us_per(cpu(&s)),
        us_per(total_cpu)
    )
}

/// Runs a publisher and a subscriber plugin until both printed their `zc`
/// line.
fn runtime_case(dir: &Path, exec: &str, mode: &str, size: usize, n: u64) -> (String, String) {
    let args = |role: &str| -> Vec<String> {
        let mut a = vec![];
        if exec == TESTEE {
            a.push("zc".into());
        }
        a.extend([role.to_string(), size.to_string(), n.to_string()]);
        a.push(mode.into());
        a
    };
    let plugins = vec![
        plugin(dir, "zpub", exec, &args("pub"), "publish", size),
        plugin(dir, "zsub", exec, &args("sub"), "subscribe", size),
    ];
    let cfg = Config {
        state_dir: dir.join("state"),
        stop_grace: Duration::from_millis(300),
        cgroup: false,
        run_as: RunAs::Same,
        ..Config::default()
    };
    let (mut sup, _) = Supervisor::new(cfg, plugins).unwrap();
    sup.start_all();
    let end = Instant::now() + Duration::from_secs(300);
    let line = |sup: &Supervisor, name: &str, role: &str| {
        let log = fs::read_to_string(sup.log_path(name)).unwrap_or_default();
        log.lines()
            .find(|l| l.starts_with(&format!("zc {role} ")))
            .map(str::to_string)
    };
    loop {
        sup.tick();
        if let (Some(p), Some(s)) = (line(&sup, "zpub", "pub"), line(&sup, "zsub", "sub")) {
            sup.shutdown();
            return (p, s);
        }
        assert!(
            Instant::now() < end,
            "{exec} {mode} {size}: {:?}\n{}",
            sup.status(),
            fs::read_to_string(sup.log_path("zsub")).unwrap_or_default()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Two processes on a Unix stream socket: the Rust testee or zc.py.
fn socket_case(dir: &Path, python: bool, size: usize, n: u64) -> (String, String) {
    let path = dir.join("zc.sock");
    let _ = fs::remove_file(&path);
    let run = |role: &str| {
        let mut c = if python {
            let mut c = Command::new("python3");
            c.arg(Path::new(BENCH).join("zc.py"));
            c
        } else {
            let mut c = Command::new(TESTEE);
            c.arg("zc");
            c
        };
        c.arg(role)
            .arg(&path)
            .args([size.to_string(), n.to_string()])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    };
    let sub = run("socksub");
    let end = Instant::now() + Duration::from_secs(10);
    while !path.exists() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    let publ = run("sockpub");
    let out = |c: std::process::Child| {
        let o = c.wait_with_output().unwrap();
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .find(|l| l.starts_with("zc "))
            .unwrap_or_default()
            .to_string()
    };
    let p = out(publ);
    (p, out(sub))
}

#[test]
#[ignore = "benchmark: scripts/zero_copy_bench.py"]
fn zero_copy_baseline() {
    let d = tmp("base");
    let cc = d.join("zc-c");
    // -O3: the Rust paths are release builds (opt-level 3); faz-9/01-02b
    // measured the C paths at -O2.
    // Extra C flags, e.g. `-march=x86-64-v3` next to an x86-64-v3 Rust build.
    let cflags = std::env::var("SERVESLOT_ZC_CFLAGS").unwrap_or_default();
    let built = Command::new("cc")
        .args(cflags.split_whitespace())
        .args(["-O3", "-Wall", "-Wextra", "-Werror", "-std=c11", "-I"])
        .arg(Path::new(ROOT).join("sdk/c"))
        .arg("-o")
        .arg(&cc)
        .arg(Path::new(BENCH).join("zc.c"))
        .status()
        .expect("cc");
    assert!(built.success(), "zc.c failed to build");
    let sizes: Vec<usize> = std::env::var("SERVESLOT_ZC_SIZES")
        .unwrap_or_else(|_| "65536,1048576,4194304".into())
        .split(',')
        .map(|s| s.trim().parse().unwrap())
        .collect();
    // Optional comma-separated subset of path names (all by default).
    let only = std::env::var("SERVESLOT_ZC_PATHS").ok();
    let wanted = |path: &str| {
        only.as_deref()
            .is_none_or(|o| o.split(',').any(|p| p == path))
    };
    let mut out = Vec::new();
    for &size in &sizes {
        let n = records(size);
        let cases: [(&str, &str, &str); 10] = [
            ("rust-copy", TESTEE, "copy"),
            ("rust-inplace", TESTEE, "inplace"),
            ("rust-loan", TESTEE, "loan"),
            ("rust-loan-call", TESTEE, "loan-call"),
            ("c-copy", cc.to_str().unwrap(), "copy"),
            ("c-inplace", cc.to_str().unwrap(), "inplace"),
            ("python-copy", "zc.py", "copy"),
            ("python-inplace", "zc.py", "inplace"),
            ("python-touch-copy", "zc.py", "touch-copy"),
            ("python-touch-inplace", "zc.py", "touch-inplace"),
        ];
        for (path, exec, mode) in cases {
            if !wanted(path) {
                continue;
            }
            let cd = d.join(format!("{path}-{size}"));
            let (p, s) = runtime_case(&cd, exec, mode, size, n);
            let r = result(path, size, n, &p, &s);
            eprintln!("{r}");
            out.push(r);
        }
        for (path, python) in [("socket-rust", false), ("socket-python", true)] {
            if wanted(path) {
                let (p, s) = socket_case(&d, python, size, n);
                let r = result(path, size, n, &p, &s);
                eprintln!("{r}");
                out.push(r);
            }
        }
    }
    if let Ok(f) = std::env::var("SERVESLOT_ZC_OUT") {
        fs::write(f, out.join("\n") + "\n").unwrap();
    }
    let _ = fs::remove_dir_all(&d);
}
