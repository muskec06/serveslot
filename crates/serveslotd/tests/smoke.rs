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

/// Running and not a zombie.
#[cfg(windows)]
fn alive(pid: u32) -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
}

/// Running and not a zombie.
#[cfg(unix)]
fn alive(pid: u32) -> bool {
    if cfg!(target_os = "linux") {
        return match fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(s) => s.rsplit(')').next().unwrap().split_whitespace().next() != Some("Z"),
            Err(_) => false,
        };
    }
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    let stat = stat.trim();
    !stat.is_empty() && !stat.starts_with('Z')
}

/// Kills `pid` at once (SIGKILL; Windows: TerminateProcess).
fn kill9(pid: u32) {
    let ok = if cfg!(windows) {
        Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .status()
    } else {
        Command::new("kill").args(["-9", &pid.to_string()]).status()
    }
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

/// The line hook gets every plugin's output under its name: the first line,
/// the line of a restarted plugin and of a plugin added while running.
#[test]
fn line_sink_gets_plugin_lines_live() {
    use serveslot_core::logfile::LineSink;
    use std::sync::{Arc, Mutex};
    let d = tmp("sink");
    let (slots, _) = chain(&d);
    let got = Arc::new(Mutex::new(Vec::<String>::new()));
    let g = Arc::clone(&got);
    let cfg = Config {
        line_sink: Some(LineSink::new(move |n, l| {
            g.lock().unwrap().push(format!("{n}: {l}"))
        })),
        ..cfg(&d)
    };
    let (mut sup, _) = serveslotd::start(&slots, cfg).expect("start");
    let has = |line: String| {
        let got = Arc::clone(&got);
        move |_: &[Status]| got.lock().unwrap().contains(&line)
    };
    let st = wait(&mut sup, "running", |st| pid_of(st, "source").is_some());
    let first = pid_of(&st, "source").unwrap();
    wait(
        &mut sup,
        "first line",
        has(format!("source: ready source pid {first}")),
    );

    kill9(first);
    let st = wait(&mut sup, "restart", |st| {
        pid_of(st, "source").is_some_and(|p| p != first)
    });
    let second = pid_of(&st, "source").unwrap();
    wait(
        &mut sup,
        "line after restart",
        has(format!("source: ready source pid {second}")),
    );

    let extra = d.join("extra");
    fs::create_dir_all(extra.join("late")).unwrap();
    fs::write(extra.join("late").join("slot.toml"), late_manifest()).unwrap();
    let late = serveslot_core::manifest::check_dir(&extra).loaded.remove(0);
    sup.add(late).expect("add");
    wait(
        &mut sup,
        "late first line",
        has("late: late started".into()),
    );

    sup.shutdown();
    // The file log is still written.
    assert!(fs::read_to_string(sup.log_path("source"))
        .unwrap()
        .contains(&format!("pid {second}")));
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

/// A shell plugin that prints one line and keeps running.
#[cfg(unix)]
fn late_manifest() -> String {
    "name = \"late\"\nversion = \"1\"\nexec = \"/bin/sh\"\n\
     args = [\"-c\", \"echo late started; exec sleep 30\"]\n"
        .into()
}

#[cfg(windows)]
fn late_manifest() -> String {
    let cmd = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\cmd.exe");
    format!(
        "name = \"late\"\nversion = \"1\"\nexec = {:?}\n\
         args = [\"/c\", \"echo late started& ping -n 30 127.0.0.1 >nul\"]\n",
        cmd.display().to_string()
    )
}

/// faz-8/06e P3: a slot the daemon cannot run (here: a second publisher of
/// a topic) is skipped with a warning; the others start.
#[test]
fn a_broken_slot_does_not_stop_the_others() {
    let d = tmp("skip");
    let slots = d.join("slots");
    for name in ["a", "b"] {
        fs::create_dir_all(slots.join(name)).unwrap();
        fs::write(
            slots.join(name).join("slot.toml"),
            format!(
                "name = {name:?}\nversion = \"1\"\nexec = \"/bin/sleep\"\nargs = [\"30\"]\n\
                 [[publish]]\ntopic = \"t\"\nrecord_size = 64\n"
            ),
        )
        .unwrap();
    }
    let cfg = Config {
        state_dir: d.join("state"),
        cgroup: false,
        run_as: RunAs::Same,
        stop_grace: Duration::from_millis(200),
        ..Config::default()
    };
    let (mut sup, warnings) = serveslotd::start(&slots, cfg).unwrap();
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("skipped:") && w.contains("already claimed")),
        "{warnings:?}"
    );
    let names: Vec<String> = sup.status().into_iter().map(|s| s.name).collect();
    assert_eq!(names, ["a"]);
    sup.shutdown();
    let _ = fs::remove_dir_all(&d);
}
