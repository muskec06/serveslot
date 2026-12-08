//! `serveslotd status` and the metrics file report a running chain:
//! plugin states, restarts, uptime, published records and backlog.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serveslot_core::supervisor::RunAs;
use serveslotd::{status, Config, Observe};

const SOURCE: &str = env!("CARGO_BIN_EXE_serveslot-demo-source");
const SINK: &str = env!("CARGO_BIN_EXE_serveslot-demo-sink");
const SERVESLOTD: &str = env!("CARGO_BIN_EXE_serveslotd");

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("serveslot-status-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// source -> sink over a lossless topic.
fn chain(dir: &Path) -> PathBuf {
    let slots = dir.join("slots");
    let write = |name: &str, text: String| {
        fs::create_dir_all(slots.join(name)).unwrap();
        fs::write(slots.join(name).join("slot.toml"), text).unwrap();
    };
    write(
        "source",
        format!(
            "name = \"source\"\nversion = \"1\"\nexec = {SOURCE:?}\n\n\
             [[publish]]\ntopic = \"demo/count\"\nrecord_size = 8\nlossless = true\n"
        ),
    );
    write(
        "sink",
        format!(
            "name = \"sink\"\nversion = \"1\"\nexec = {SINK:?}\nargs = [{:?}]\n\n\
             [needs]\nwrite = [{:?}]\n\n\
             [[subscribe]]\ntopic = \"demo/count\"\nrecord_size = 8\n",
            dir.join("sink.report").display().to_string(),
            dir.display().to_string(),
        ),
    );
    slots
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

/// The number after `"<key>":` in the object of plugin/topic `name`.
fn field(json: &str, name: &str, key: &str) -> Option<String> {
    let at = json.find(&format!("{{\"name\":\"{name}\""))?;
    let obj = &json[at..at + json[at..].find('}')?];
    let v = &obj[obj.find(&format!("\"{key}\":"))? + key.len() + 3..];
    Some(v.split([',', '}']).next()?.trim_matches('"').to_string())
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn status_and_metrics_report_the_chain() {
    let dir = tmp("chain");
    let slots = chain(&dir);
    let state = dir.join("state");
    let metrics = dir.join("serveslot.prom");
    let stop = Arc::new(AtomicBool::new(false));
    let daemon = {
        let (slots, stop, cfg) = (slots.clone(), Arc::clone(&stop), cfg(&dir));
        let observe = Observe {
            control: true,
            metrics_file: Some(metrics.clone()),
        };
        std::thread::spawn(move || {
            serveslotd::run_observed(&slots, cfg, &stop, None, &observe, |_| {})
        })
    };

    let mut json = String::new();
    wait_for("both plugins running and records flowing", || {
        json = status::query(&state, true).unwrap_or_default();
        field(&json, "source", "state").as_deref() == Some("running")
            && field(&json, "sink", "state").as_deref() == Some("running")
            && field(&json, "demo/count", "published")
                .and_then(|p| p.parse::<u64>().ok())
                .is_some_and(|p| p > 0)
    });
    assert!(json.contains("\"lossless\":true"), "{json}");
    assert!(json.contains("\"backlog\":{\"sink\":"), "{json}");
    assert_eq!(field(&json, "sink", "restarts").as_deref(), Some("0"));

    // Killing the sink shows up as a restart with its exit.
    let pid: u32 = field(&json, "sink", "pid").unwrap().parse().unwrap();
    assert!(Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap()
        .success());
    wait_for("sink restarted", || {
        json = status::query(&state, true).unwrap_or_default();
        field(&json, "sink", "restarts").as_deref() == Some("1")
            && field(&json, "sink", "state").as_deref() == Some("running")
    });
    assert_eq!(
        field(&json, "sink", "last_exit").as_deref(),
        Some("signal 9")
    );
    assert_eq!(field(&json, "source", "restarts").as_deref(), Some("0"));
    let up: f64 = field(&json, "source", "uptime_s").unwrap().parse().unwrap();
    assert!(up > 0.0, "{json}");

    // The CLI prints the same daemon, as JSON and as a table.
    let out = Command::new(SERVESLOTD)
        .args(["status", "--json", "--state-dir"])
        .arg(&state)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let cli = String::from_utf8(out.stdout).unwrap();
    assert!(cli.starts_with("{\"version\":"), "{cli}");
    let out = Command::new(SERVESLOTD)
        .args(["status", "--state-dir"])
        .arg(&state)
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("PLUGIN") && text.contains("sink") && text.contains("lossless"),
        "{text}"
    );

    // The metrics file follows within its period.
    wait_for("metrics file with the restart", || {
        fs::read_to_string(&metrics).is_ok_and(|m| {
            m.contains("serveslot_plugin_restarts_total{plugin=\"sink\"} 1\n")
                && m.contains("serveslot_plugin_up{plugin=\"source\"} 1\n")
                && m.contains("serveslot_topic_published_total{topic=\"demo/count\"}")
                && m.contains(
                    "serveslot_topic_backlog_records{topic=\"demo/count\",subscriber=\"sink\"}",
                )
        })
    });

    stop.store(true, Ordering::Relaxed);
    daemon.join().unwrap().unwrap();
    assert!(
        !status::socket_path(&state).exists(),
        "socket removed on exit"
    );
    let err = Command::new(SERVESLOTD)
        .args(["status", "--state-dir"])
        .arg(&state)
        .output()
        .unwrap();
    assert!(!err.status.success());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn second_daemon_does_not_steal_the_socket() {
    let dir = tmp("twice");
    let state = dir.join("state");
    let first = status::ControlSocket::bind(&state).unwrap();
    let e = status::ControlSocket::bind(&state).err().expect("refused");
    assert_eq!(e.kind(), std::io::ErrorKind::AddrInUse);
    drop(first);
    // A stale socket file (crashed daemon) is replaced.
    let stale = std::os::unix::net::UnixListener::bind(status::socket_path(&state)).unwrap();
    drop(stale);
    let again = status::ControlSocket::bind(&state).unwrap();
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(status::socket_path(&state))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    drop(again);
    let _ = fs::remove_dir_all(&dir);
}
