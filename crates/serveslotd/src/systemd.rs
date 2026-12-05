//! systemd integration with std only: readiness/watchdog notifications
//! (`sd_notify` protocol) and plugin logs forwarded to journald with the
//! plugin's name as `SYSLOG_IDENTIFIER`.
//!
//! The core writes each plugin's stdout/stderr to
//! `<state>/<name>/plugin.log` (rotated to `plugin.log.1`) and hands every
//! line to the supervisor's line hook as well; [`journal_sink`] is that hook
//! (faz-1/04, replaces following the files, D-011 → D-024).

use std::io;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serveslot_core::logfile::LineSink;

/// Default journald native socket.
pub const JOURNAL_SOCKET: &str = "/run/systemd/journal/socket";

/// Sends `state` (e.g. `READY=1`) to `$NOTIFY_SOCKET`; no-op without it.
pub fn notify(state: &str) -> io::Result<()> {
    match std::env::var_os("NOTIFY_SOCKET") {
        Some(p) => notify_to(Path::new(&p), state),
        None => Ok(()),
    }
}

/// Sends a notification to `socket` (`@name` = abstract namespace).
pub fn notify_to(socket: &Path, state: &str) -> io::Result<()> {
    let sock = UnixDatagram::unbound()?;
    let raw = socket.as_os_str().as_encoded_bytes();
    if let Some(name) = raw.strip_prefix(b"@") {
        #[cfg(target_os = "linux")]
        {
            use std::os::linux::net::SocketAddrExt;
            let addr = std::os::unix::net::SocketAddr::from_abstract_name(name)?;
            sock.send_to_addr(state.as_bytes(), &addr)?;
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = name;
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "abstract sockets need Linux",
            ));
        }
    } else {
        sock.send_to(state.as_bytes(), socket)?;
    }
    Ok(())
}

/// Half the watchdog interval systemd asked for (`WATCHDOG_USEC`), if any
/// and if it is meant for this process (`WATCHDOG_PID`).
pub fn watchdog_interval() -> Option<Duration> {
    let usec: u64 = std::env::var("WATCHDOG_USEC").ok()?.parse().ok()?;
    if let Ok(pid) = std::env::var("WATCHDOG_PID") {
        if pid.parse::<u32>().ok()? != std::process::id() {
            return None;
        }
    }
    (usec > 0).then(|| Duration::from_micros(usec / 2))
}

/// journald native protocol writer.
pub struct Journal {
    sock: UnixDatagram,
    path: PathBuf,
}

impl Journal {
    /// Connects when the process runs under systemd with its output going to
    /// the journal (`$JOURNAL_STREAM`) and the native socket exists.
    pub fn detect() -> Option<Journal> {
        std::env::var_os("JOURNAL_STREAM")?;
        Journal::open(Path::new(JOURNAL_SOCKET)).ok()
    }

    pub fn open(path: &Path) -> io::Result<Journal> {
        let sock = UnixDatagram::unbound()?;
        // Probe once so a missing socket is reported here, not per line.
        std::fs::metadata(path)?;
        Ok(Journal {
            sock,
            path: path.to_path_buf(),
        })
    }

    /// One entry; `priority` is syslog's (6 = info).
    pub fn send(&self, ident: &str, priority: u8, msg: &str) -> io::Result<()> {
        let msg = msg.replace('\n', " ");
        let entry = format!("MESSAGE={msg}\nSYSLOG_IDENTIFIER={ident}\nPRIORITY={priority}\n");
        self.sock.send_to(entry.as_bytes(), &self.path).map(|_| ())
    }
}

/// Line hook forwarding plugin output to journald (priority info, the
/// plugin's name as identifier), or `None` when not running under journald.
pub fn journal_sink() -> Option<LineSink> {
    let j = Journal::detect()?;
    Some(LineSink::new(move |name, line| {
        let _ = j.send(name, 6, line);
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("serveslot-sd-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn notify_and_journal_send_datagrams() {
        let d = tmp("notify");
        let n = d.join("notify.sock");
        let rx = UnixDatagram::bind(&n).unwrap();
        notify_to(&n, "READY=1").unwrap();
        let mut buf = [0u8; 256];
        let k = rx.recv(&mut buf).unwrap();
        assert_eq!(&buf[..k], b"READY=1");

        let j = d.join("journal.sock");
        let jrx = UnixDatagram::bind(&j).unwrap();
        Journal::open(&j)
            .unwrap()
            .send("sink", 6, "hello\nworld")
            .unwrap();
        let k = jrx.recv(&mut buf).unwrap();
        assert_eq!(
            std::str::from_utf8(&buf[..k]).unwrap(),
            "MESSAGE=hello world\nSYSLOG_IDENTIFIER=sink\nPRIORITY=6\n"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn abstract_notify_socket() {
        use std::os::linux::net::SocketAddrExt;
        let name = format!("serveslot-test-{}", std::process::id());
        let addr = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes()).unwrap();
        let rx = UnixDatagram::bind_addr(&addr).unwrap();
        notify_to(Path::new(&format!("@{name}")), "STOPPING=1").unwrap();
        let mut buf = [0u8; 64];
        let k = rx.recv(&mut buf).unwrap();
        assert_eq!(&buf[..k], b"STOPPING=1");
    }
}
