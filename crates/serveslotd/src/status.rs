//! Observability (faz-5/03): `serveslotd status` over a local control
//! socket and an optional Prometheus text file for node_exporter's
//! textfile collector. No network listener is opened.
//!
//! The control socket is `<state dir>/serveslotd.sock`, mode 0600: only
//! root (or the user serveslotd runs as) can ask; a non-root serveslotd
//! also refuses peers outside its user namespace (its own plugins). A client sends one line,
//! `json` or `text`, and reads the answer until the daemon closes.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serveslot_core::supervisor::{Exit, State, Supervisor};

/// File name of the control socket inside the state folder.
pub const SOCKET_NAME: &str = "serveslotd.sock";
/// How often the metrics file is rewritten.
pub const METRICS_EVERY: Duration = Duration::from_secs(2);

/// One plugin in a [`Snapshot`].
#[derive(Debug, Clone, PartialEq)]
pub struct Plugin {
    pub name: String,
    /// `running`, `backoff`, `done`, `failed` or `stopped`.
    pub state: &'static str,
    /// Reason of a `failed` state.
    pub reason: Option<String>,
    pub pid: Option<u32>,
    pub restarts: u32,
    pub uptime_s: Option<f64>,
    /// `code N`, `signal N` or `out of memory`.
    pub last_exit: Option<String>,
}

/// One topic in a [`Snapshot`].
#[derive(Debug, Clone, PartialEq)]
pub struct Topic {
    pub name: String,
    pub record_size: u32,
    pub capacity: u32,
    pub lossless: bool,
    /// Records published since serveslotd started.
    pub published: u64,
    /// Lossless topics: `(subscriber, records it has not read yet)` for
    /// every subscriber that holds its cursor.
    pub backlog: Vec<(String, u64)>,
}

/// What `serveslotd status` reports.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub version: &'static str,
    pub pid: u32,
    pub uptime_s: f64,
    pub plugins: Vec<Plugin>,
    pub topics: Vec<Topic>,
}

struct Watched {
    name: String,
    record_size: u32,
    capacity: u32,
    lossless: bool,
    sub: serveslot_sdk::Subscriber,
    /// Cursor slot → subscriber plugin.
    owners: Vec<(u32, String)>,
}

/// Collects [`Snapshot`]s of a running supervisor. Each topic is mapped
/// read-only once; a snapshot reads a few shared words, no syscalls.
pub struct Observer {
    started: Instant,
    topics: Vec<Watched>,
}

impl Observer {
    /// Maps every topic of `sup`'s bus (topics do not change while
    /// serveslotd runs). Returns the observer and warnings.
    pub fn new(sup: &Supervisor) -> (Self, Vec<String>) {
        let mut warnings = Vec::new();
        let mut topics = Vec::new();
        for t in sup.bus().topics() {
            match t.subscriber() {
                Ok(sub) => topics.push(Watched {
                    name: t.name.clone(),
                    record_size: t.record_size,
                    capacity: t.capacity,
                    lossless: t.lossless,
                    sub,
                    owners: t.cursors.iter().map(|(p, &i)| (i, p.clone())).collect(),
                }),
                Err(e) => warnings.push(format!("status: cannot watch topic {}: {e}", t.name)),
            }
        }
        (
            Self {
                started: Instant::now(),
                topics,
            },
            warnings,
        )
    }

    pub fn snapshot(&self, sup: &Supervisor) -> Snapshot {
        let now = Instant::now();
        let plugins = sup
            .status()
            .into_iter()
            .map(|s| {
                let (state, reason, pid) = match &s.state {
                    State::Running { pid } => ("running", None, Some(*pid)),
                    State::Backoff => ("backoff", None, None),
                    State::Done => ("done", None, None),
                    State::Failed(r) => ("failed", Some(r.clone()), None),
                    State::Stopped => ("stopped", None, None),
                };
                Plugin {
                    uptime_s: sup
                        .running_since(&s.name)
                        .map(|t| now.duration_since(t).as_secs_f64()),
                    name: s.name,
                    state,
                    reason,
                    pid,
                    restarts: s.restarts,
                    last_exit: s.last_exit.map(|e| match e {
                        Exit::Code(c) => format!("code {c}"),
                        Exit::Signal(n) => format!("signal {n}"),
                        Exit::OutOfMemory => "out of memory".into(),
                    }),
                }
            })
            .collect();
        let topics = self
            .topics
            .iter()
            .map(|w| {
                let published = w.sub.published();
                let backlog = w
                    .sub
                    .cursors()
                    .into_iter()
                    .filter_map(|(slot, next)| {
                        let owner = w.owners.iter().find(|(i, _)| *i == slot)?;
                        Some((owner.1.clone(), published.saturating_sub(next)))
                    })
                    .collect();
                Topic {
                    name: w.name.clone(),
                    record_size: w.record_size,
                    capacity: w.capacity,
                    lossless: w.lossless,
                    published,
                    backlog,
                }
            })
            .collect();
        Snapshot {
            version: env!("CARGO_PKG_VERSION"),
            pid: std::process::id(),
            uptime_s: now.duration_since(self.started).as_secs_f64(),
            plugins,
            topics,
        }
    }
}

fn json_str(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn json_opt_str(out: &mut String, s: Option<&str>) {
    match s {
        Some(s) => json_str(out, s),
        None => out.push_str("null"),
    }
}

fn json_opt<T: std::fmt::Display>(out: &mut String, v: Option<T>) {
    match v {
        Some(v) => {
            let _ = write!(out, "{v}");
        }
        None => out.push_str("null"),
    }
}

impl Snapshot {
    /// One JSON object (stable field names; see docs/SERVER.md).
    pub fn to_json(&self) -> String {
        let mut o = String::new();
        let _ = write!(
            o,
            "{{\"version\":\"{}\",\"pid\":{},\"uptime_s\":{:.3},\"plugins\":[",
            self.version, self.pid, self.uptime_s
        );
        for (i, p) in self.plugins.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            o.push_str("{\"name\":");
            json_str(&mut o, &p.name);
            let _ = write!(o, ",\"state\":\"{}\",\"reason\":", p.state);
            json_opt_str(&mut o, p.reason.as_deref());
            o.push_str(",\"pid\":");
            json_opt(&mut o, p.pid);
            let _ = write!(o, ",\"restarts\":{},\"uptime_s\":", p.restarts);
            json_opt(&mut o, p.uptime_s.map(|u| format!("{u:.3}")));
            o.push_str(",\"last_exit\":");
            json_opt_str(&mut o, p.last_exit.as_deref());
            o.push('}');
        }
        o.push_str("],\"topics\":[");
        for (i, t) in self.topics.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            o.push_str("{\"name\":");
            json_str(&mut o, &t.name);
            let _ = write!(
                o,
                ",\"record_size\":{},\"capacity\":{},\"lossless\":{},\"published\":{},\"backlog\":{{",
                t.record_size, t.capacity, t.lossless, t.published
            );
            for (j, (sub, n)) in t.backlog.iter().enumerate() {
                if j > 0 {
                    o.push(',');
                }
                json_str(&mut o, sub);
                let _ = write!(o, ":{n}");
            }
            o.push_str("}}");
        }
        o.push_str("]}");
        o
    }

    /// Human-readable tables.
    pub fn to_text(&self) -> String {
        let mut o = String::new();
        let _ = writeln!(
            o,
            "serveslotd {} (pid {}, up {})",
            self.version,
            self.pid,
            human(self.uptime_s)
        );
        let w = self
            .plugins
            .iter()
            .map(|p| p.name.len())
            .chain([6])
            .max()
            .unwrap_or(6);
        let _ = writeln!(
            o,
            "\n{:w$}  {:8}  {:>8}  {:>8}  {:>8}  LAST EXIT",
            "PLUGIN", "STATE", "PID", "RESTARTS", "UPTIME"
        );
        for p in &self.plugins {
            let state = match &p.reason {
                Some(r) => format!("{} ({r})", p.state),
                None => p.state.to_string(),
            };
            let _ = writeln!(
                o,
                "{:w$}  {:8}  {:>8}  {:>8}  {:>8}  {}",
                p.name,
                state,
                p.pid.map_or("-".into(), |v| v.to_string()),
                p.restarts,
                p.uptime_s.map_or("-".into(), human),
                p.last_exit.as_deref().unwrap_or("-"),
            );
        }
        if !self.topics.is_empty() {
            let w = self
                .topics
                .iter()
                .map(|t| t.name.len())
                .chain([5])
                .max()
                .unwrap_or(5);
            let _ = writeln!(
                o,
                "\n{:w$}  {:8}  {:>12}  BACKLOG",
                "TOPIC", "FLOW", "PUBLISHED"
            );
            for t in &self.topics {
                let backlog = if t.backlog.is_empty() {
                    "-".to_string()
                } else {
                    t.backlog
                        .iter()
                        .map(|(s, n)| format!("{s}={n}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                };
                let _ = writeln!(
                    o,
                    "{:w$}  {:8}  {:>12}  {backlog}",
                    t.name,
                    if t.lossless { "lossless" } else { "lossy" },
                    t.published
                );
            }
        }
        o
    }

    /// Prometheus text exposition format (version 0.0.4).
    pub fn to_prometheus(&self) -> String {
        let mut o = String::new();
        let help = |o: &mut String, name: &str, kind: &str, text: &str| {
            let _ = writeln!(o, "# HELP {name} {text}\n# TYPE {name} {kind}");
        };
        help(
            &mut o,
            "serveslot_build_info",
            "gauge",
            "Version of the running serveslotd.",
        );
        let _ = writeln!(
            o,
            "serveslot_build_info{{version=\"{}\"}} 1",
            label(self.version)
        );
        help(
            &mut o,
            "serveslot_uptime_seconds",
            "gauge",
            "Seconds since serveslotd started.",
        );
        let _ = writeln!(o, "serveslot_uptime_seconds {:.3}", self.uptime_s);
        help(
            &mut o,
            "serveslot_plugin_up",
            "gauge",
            "1 if the plugin is running, else 0.",
        );
        for p in &self.plugins {
            let _ = writeln!(
                o,
                "serveslot_plugin_up{{plugin=\"{}\"}} {}",
                label(&p.name),
                u8::from(p.state == "running")
            );
        }
        help(
            &mut o,
            "serveslot_plugin_state",
            "gauge",
            "Lifecycle state of the plugin (1 for the current state).",
        );
        for p in &self.plugins {
            let _ = writeln!(
                o,
                "serveslot_plugin_state{{plugin=\"{}\",state=\"{}\"}} 1",
                label(&p.name),
                p.state
            );
        }
        help(
            &mut o,
            "serveslot_plugin_restarts_total",
            "counter",
            "Restarts of the plugin since serveslotd started.",
        );
        for p in &self.plugins {
            let _ = writeln!(
                o,
                "serveslot_plugin_restarts_total{{plugin=\"{}\"}} {}",
                label(&p.name),
                p.restarts
            );
        }
        help(
            &mut o,
            "serveslot_plugin_uptime_seconds",
            "gauge",
            "Seconds since the running instance started.",
        );
        for p in &self.plugins {
            if let Some(u) = p.uptime_s {
                let _ = writeln!(
                    o,
                    "serveslot_plugin_uptime_seconds{{plugin=\"{}\"}} {u:.3}",
                    label(&p.name)
                );
            }
        }
        help(
            &mut o,
            "serveslot_topic_published_total",
            "counter",
            "Records published on the topic since serveslotd started.",
        );
        for t in &self.topics {
            let _ = writeln!(
                o,
                "serveslot_topic_published_total{{topic=\"{}\"}} {}",
                label(&t.name),
                t.published
            );
        }
        help(
            &mut o,
            "serveslot_topic_backlog_records",
            "gauge",
            "Lossless topics: records the subscriber has not read yet.",
        );
        for t in &self.topics {
            for (s, n) in &t.backlog {
                let _ = writeln!(
                    o,
                    "serveslot_topic_backlog_records{{topic=\"{}\",subscriber=\"{}\"}} {n}",
                    label(&t.name),
                    label(s)
                );
            }
        }
        o
    }
}

/// Escapes a Prometheus label value.
fn label(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

fn human(s: f64) -> String {
    let s = s as u64;
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m{:02}s", s / 60, s % 60),
        3600..=86399 => format!("{}h{:02}m", s / 3600, s % 3600 / 60),
        _ => format!("{}d{:02}h", s / 86400, s % 86400 / 3600),
    }
}

/// Writes `text` to `path` atomically (temporary file, then rename), so a
/// collector never reads half a file.
pub fn write_atomic(path: &Path, text: &str) -> io::Result<()> {
    // An unpredictable temporary name (faz-8/06e P8): the daemon may run as
    // root and write into a folder others can write.
    serveslot_core::osutil::write_replace(path, text.as_bytes(), 0o644)
}

/// Path of the control socket for `state_dir`.
pub fn socket_path(state_dir: &Path) -> PathBuf {
    state_dir.join(SOCKET_NAME)
}

#[cfg(unix)]
pub use unix::{query, ControlSocket};

#[cfg(unix)]
mod unix {
    use std::io::{self, Read, Write};
    use std::os::fd::AsFd;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    /// The daemon's end of the control socket.
    pub struct ControlSocket {
        listener: UnixListener,
        path: PathBuf,
    }

    impl ControlSocket {
        /// Binds `<state_dir>/serveslotd.sock` (mode 0600). Refuses if
        /// another serveslotd already answers there; a stale file is
        /// replaced.
        pub fn bind(state_dir: &Path) -> io::Result<Self> {
            std::fs::create_dir_all(state_dir)?;
            let path = super::socket_path(state_dir);
            if UnixStream::connect(&path).is_ok() {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    format!("another serveslotd answers on {}", path.display()),
                ));
            }
            let _ = std::fs::remove_file(&path);
            // Bind with a private umask-independent mode: create, then
            // restrict before anyone can be expected to connect.
            let listener = UnixListener::bind(&path)?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
            listener.set_nonblocking(true)?;
            Ok(Self { listener, path })
        }

        /// Answers up to [`MAX_PER_TURN`] pending clients, each within
        /// [`CLIENT_BUDGET`]; `render(json)` gives the reply.
        /// Never blocks for long: a client gets 500 ms to send its line.
        /// The listening socket, readable when a client connects.
        pub fn fd(&self) -> std::os::fd::BorrowedFd<'_> {
            use std::os::fd::AsFd;
            self.listener.as_fd()
        }

        pub fn serve(&self, mut render: impl FnMut(bool) -> String) {
            // At most a few clients per call: the loop serves the rest at
            // its next turn, plugins keep being supervised meanwhile.
            for _ in 0..MAX_PER_TURN {
                let Ok((stream, _)) = self.listener.accept() else {
                    break;
                };
                // A plugin of a non-root serveslotd has the same uid, so
                // the socket's mode does not keep it out: check the peer.
                if !serveslot_core::platform::child::peer_trusted(stream.as_fd()) {
                    continue;
                }
                let _ = answer(stream, &mut render);
            }
        }
    }

    /// Clients answered per [`ControlSocket::serve`] call.
    const MAX_PER_TURN: usize = 8;
    /// The whole exchange with one client, request and reply (faz-8/06e P9:
    /// a per-read timeout let a client that sends a byte at a time hold
    /// the main loop for half a minute).
    pub(crate) const CLIENT_BUDGET: Duration = Duration::from_secs(1);

    fn answer(stream: UnixStream, render: &mut impl FnMut(bool) -> String) -> io::Result<()> {
        let end = std::time::Instant::now() + CLIENT_BUDGET;
        let left = || {
            end.checked_duration_since(std::time::Instant::now())
                .filter(|d| !d.is_zero())
                .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "status client too slow"))
        };
        stream.set_nonblocking(false)?;
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        while line.len() < 64 && !line.ends_with(b"\n") {
            stream.set_read_timeout(Some(left()?))?;
            match (&stream).read(&mut byte)? {
                0 => break,
                _ => line.push(byte[0]),
            }
        }
        let reply = match String::from_utf8_lossy(&line).trim() {
            "json" => render(true),
            "text" => render(false),
            other => format!("error: unknown request {other:?} (json or text)\n"),
        };
        let mut rest = reply.as_bytes();
        while !rest.is_empty() {
            stream.set_write_timeout(Some(left()?))?;
            let n = (&stream).write(rest)?;
            if n == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            rest = &rest[n..];
        }
        Ok(())
    }

    impl Drop for ControlSocket {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.path);
        }
    }

    /// Client side: asks the serveslotd whose state folder is `state_dir`.
    pub fn query(state_dir: &Path, json: bool) -> io::Result<String> {
        let path = super::socket_path(state_dir);
        let mut s = UnixStream::connect(&path).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("cannot reach serveslotd on {}: {e}", path.display()),
            )
        })?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        s.write_all(if json { b"json\n" } else { b"text\n" })?;
        let mut out = String::new();
        s.read_to_string(&mut out)?;
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// faz-8/06e P9: a client that sends one byte at a time cannot hold
        /// the daemon's loop beyond its budget.
        #[test]
        fn a_slow_client_is_cut_off() {
            let d = std::env::temp_dir().join(format!("serveslot-p9-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            let sock = ControlSocket::bind(&d).unwrap();
            let path = super::super::socket_path(&d);
            let client = std::thread::spawn(move || {
                let mut s = UnixStream::connect(&path).unwrap();
                for _ in 0..20 {
                    if s.write_all(b"j").is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(300));
                }
            });
            std::thread::sleep(Duration::from_millis(100));
            let t0 = std::time::Instant::now();
            sock.serve(|_| "x\n".into());
            let took = t0.elapsed();
            assert!(
                took < CLIENT_BUDGET + Duration::from_millis(500),
                "{took:?}"
            );
            drop(sock);
            let _ = client.join();
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Snapshot {
        Snapshot {
            version: "9.9.9",
            pid: 42,
            uptime_s: 3725.5,
            plugins: vec![
                Plugin {
                    name: "a\"b".into(),
                    state: "running",
                    reason: None,
                    pid: Some(7),
                    restarts: 2,
                    uptime_s: Some(1.25),
                    last_exit: Some("signal 9".into()),
                },
                Plugin {
                    name: "c".into(),
                    state: "failed",
                    reason: Some("too many failures".into()),
                    pid: None,
                    restarts: 5,
                    uptime_s: None,
                    last_exit: Some("code 1".into()),
                },
            ],
            topics: vec![Topic {
                name: "t".into(),
                record_size: 64,
                capacity: 8,
                lossless: true,
                published: 100,
                backlog: vec![("c".into(), 3)],
            }],
        }
    }

    #[test]
    fn json_is_escaped_and_complete() {
        let j = sample().to_json();
        assert!(j.starts_with("{\"version\":\"9.9.9\",\"pid\":42,\"uptime_s\":3725.500"));
        assert!(j.contains("\"name\":\"a\\\"b\",\"state\":\"running\",\"reason\":null,\"pid\":7,\"restarts\":2,\"uptime_s\":1.250,\"last_exit\":\"signal 9\""));
        assert!(j.contains("\"reason\":\"too many failures\",\"pid\":null"));
        assert!(j.ends_with("\"published\":100,\"backlog\":{\"c\":3}}]}"));
    }

    #[test]
    fn prometheus_lines() {
        let p = sample().to_prometheus();
        assert!(p.contains("serveslot_plugin_up{plugin=\"a\\\"b\"} 1\n"));
        assert!(p.contains("serveslot_plugin_up{plugin=\"c\"} 0\n"));
        assert!(p.contains("serveslot_plugin_state{plugin=\"c\",state=\"failed\"} 1\n"));
        assert!(p.contains("serveslot_plugin_restarts_total{plugin=\"c\"} 5\n"));
        assert!(!p.contains("serveslot_plugin_uptime_seconds{plugin=\"c\"}"));
        assert!(p.contains("serveslot_topic_published_total{topic=\"t\"} 100\n"));
        assert!(p.contains("serveslot_topic_backlog_records{topic=\"t\",subscriber=\"c\"} 3\n"));
        assert!(p.contains("# TYPE serveslot_plugin_restarts_total counter\n"));
    }

    #[test]
    fn text_table() {
        let t = sample().to_text();
        assert!(t.starts_with("serveslotd 9.9.9 (pid 42, up 1h02m)\n"));
        assert!(t.contains("failed (too many failures)"));
        assert!(t.contains("c=3"));
    }
}
