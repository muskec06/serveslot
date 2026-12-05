//! Smoke test: a two-plugin chain (source -> sink over the shared-memory bus)
//! runs under serveslotd; killing one plugin restarts only that one.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serveslot_core::supervisor::RunAs;
use serveslotd::{Config, State, Status, Supervisor};

const SOURCE: &str = env!("CARGO_BIN_EXE_serveslot-demo-source");
const SINK: &str = env!("CARGO_BIN_EXE_serveslot-demo-sink");
const SERVESLOTD: &str = env!("CARGO_BIN_EXE_serveslotd");

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("serveslot-smoke-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// Writes `<dir>/slots/{source,sink}/slot.toml`; returns the slots folder and the sink report file.
fn chain(dir: &Path) -> (PathBuf, PathBuf) {
    let slots = dir.join("slots");
    let report = dir.join("sink.report");
    let write = |name: &str, text: String| {
        fs::create_dir_all(slots.join(name)).unwrap();
        fs::write(slots.join(name).join("slot.toml"), text).unwrap();
    };
    write(
        "source",
        format!(
            "name = \"source\"\nversion = \"1\"\nexec = {SOURCE:?}\n\n\
             [[publish]]\ntopic = \"demo/count\"\nrecord_size = 8\n"
        ),
    );
    write(
        "sink",
        format!(
            "name = \"sink\"\nversion = \"1\"\nexec = {SINK:?}\nargs = [{:?}]\n\n\
             [needs]\nwrite = [{:?}]\n\n\
             [[subscribe]]\ntopic = \"demo/count\"\nrecord_size = 8\n",
            report.display().to_string(),
            dir.display().to_string(),
        ),
    );
    (slots, report)
}

fn cfg(dir: &Path) -> Config {
    Config {
        state_dir: dir.join("state"),
        backoff_initial: Duration::from_millis(20),
        backoff_max: Duration::from_millis(100),
        max_failures: 100,
        stop_grace: Duration::from_millis(300),
        cgroup: false,
        run_as: RunAs::Same,
        ..serveslotd::server_config(None)
    }
}

fn pid_of(st: &[Status], name: &str) -> Option<u32> {
    match st.iter().find(|s| s.name == name)?.state {
        State::Running { pid } => Some(pid),
        _ => None,
    }
}

/// Ticks `sup` until `f` holds (10 s limit).
fn wait(sup: &mut Supervisor, what: &str, mut f: impl FnMut(&[Status]) -> bool) -> Vec<Status> {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        sup.tick();
        let st = sup.status();
        if f(&st) {
            return st;
        }
        assert!(
            Instant::now() < end,
            "timed out waiting for {what}; status: {st:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// (pid, last value) from the sink report.
fn report(file: &Path) -> Option<(u32, u64)> {
    let s = fs::read_to_string(file).ok()?;
    let mut it = s.split_whitespace();
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

fn alive(pid: u32) -> bool {
    match fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(s) => s.rsplit(')').next().unwrap().split_whitespace().next() != Some("Z"),
        Err(_) => false,
    }
}

fn kill9(pid: u32) {
    let ok = Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(ok.success());
}

#[test]
fn chain_runs_and_only_killed_plugin_restarts() {
    let d = tmp("chain");
    let (slots, rep) = chain(&d);
    let (mut sup, _) = serveslotd::start(&slots, cfg(&d)).expect("start");

    // Data flows source -> sink.
    let mut seen = None;
    wait(&mut sup, "data at sink", |_| {
        seen = report(&rep).filter(|r| r.1 > 5);
        seen.is_some()
    });
    let st = sup.status();
    let (source, sink) = (pid_of(&st, "source").unwrap(), pid_of(&st, "sink").unwrap());
    assert_eq!(seen.unwrap().0, sink);

    // Kill the source: it alone restarts; the sink keeps its pid and keeps receiving.
    kill9(source);
    let st = wait(&mut sup, "source restart", |st| {
        pid_of(st, "source").is_some_and(|p| p != source)
    });
    let restarted = |n: &str| st.iter().find(|s| s.name == n).unwrap().restarts;
    assert_eq!(restarted("source"), 1);
    assert_eq!(restarted("sink"), 0);
    assert_eq!(pid_of(&st, "sink"), Some(sink));
    assert!(alive(sink));
    // A restarted source counts from 0 again: a small value from the same sink pid
    // proves the new source reaches the old sink.
    fs::remove_file(&rep).unwrap();
    wait(&mut sup, "data after restart", |_| {
        report(&rep).is_some_and(|(p, n)| p == sink && n < 1000)
    });

    let new_source = pid_of(&sup.status(), "source").unwrap();
    sup.shutdown();
    assert!(!alive(sink) && !alive(new_source));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn cli_check_and_version() {
    let d = tmp("cli");
    let (slots, _) = chain(&d);
    let out = Command::new(SERVESLOTD)
        .arg("check")
        .arg(&slots)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = Command::new(SERVESLOTD)
        .arg("check")
        .arg(d.join("missing"))
        .output()
        .unwrap();
    assert!(!out.status.success());
    let out = Command::new(SERVESLOTD).arg("--version").output().unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("serveslotd "));
    let _ = fs::remove_dir_all(&d);
}
