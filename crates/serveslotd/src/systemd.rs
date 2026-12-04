//! systemd integration with std only: readiness/watchdog notifications
//! (`sd_notify` protocol) and plugin logs forwarded to journald with the
//! plugin's name as `SYSLOG_IDENTIFIER`.
//!
//! The Edgeslot core writes each plugin's stdout/stderr to
//! `<state>/<name>/plugin.log` (rotated to `plugin.log.1`). [`LogFollower`]
//! follows those files and forwards complete lines (D-011); the files stay
//! as they are.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixDatagram;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Default journald native socket.
pub const JOURNAL_SOCKET: &str = "/run/systemd/journal/socket";
/// Longest line forwarded; longer lines are cut.
const MAX_LINE: usize = 8 * 1024;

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
        use std::os::linux::net::SocketAddrExt;
        let addr = std::os::unix::net::SocketAddr::from_abstract_name(name)?;
        sock.send_to_addr(state.as_bytes(), &addr)?;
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

/// Position in one plugin's log file.
struct Cursor {
    ino: u64,
    offset: u64,
    partial: Vec<u8>,
}

/// Follows every plugin's `plugin.log` and hands out new complete lines.
#[derive(Default)]
pub struct LogFollower {
    files: BTreeMap<String, Cursor>,
}

impl LogFollower {
    /// Starts following `name` at the current end of `path` (old lines are
    /// not replayed). Following a file that does not exist yet starts at 0.
    pub fn watch(&mut self, name: &str, path: &Path) {
        if self.files.contains_key(name) {
            return;
        }
        let (ino, offset) = match std::fs::metadata(path) {
            Ok(m) => (m.ino(), m.len()),
            Err(_) => (0, 0),
        };
        self.files.insert(
            name.to_string(),
            Cursor {
                ino,
                offset,
                partial: Vec::new(),
            },
        );
    }

    /// Reads what was appended since the last poll; calls `emit(name, line)`
    /// for every complete line. `path_of(name)` gives the log path.
    pub fn poll(&mut self, path_of: impl Fn(&str) -> PathBuf, mut emit: impl FnMut(&str, &str)) {
        for (name, cur) in self.files.iter_mut() {
            let path = path_of(name);
            let Ok(meta) = std::fs::metadata(&path) else {
                continue;
            };
            if meta.ino() != cur.ino {
                // Rotated (or recreated): finish the old file, now `.1`.
                if cur.ino != 0 {
                    let old = path.with_extension("log.1");
                    if std::fs::metadata(&old).is_ok_and(|m| m.ino() == cur.ino) {
                        let _ = read_from(&old, cur.offset, &mut cur.partial);
                    }
                }
                cur.ino = meta.ino();
                cur.offset = 0;
            } else if meta.len() < cur.offset {
                cur.offset = 0; // truncated
            }
            if meta.len() > cur.offset {
                if let Ok(n) = read_from(&path, cur.offset, &mut cur.partial) {
                    cur.offset += n;
                }
            }
            emit_lines(name, &mut cur.partial, &mut emit);
        }
    }
}

fn read_from(path: &Path, offset: u64, into: &mut Vec<u8>) -> io::Result<u64> {
    let mut f = File::open(path)?;
    f.seek(SeekFrom::Start(offset))?;
    let before = into.len();
    f.read_to_end(into)?;
    Ok((into.len() - before) as u64)
}

fn emit_lines(name: &str, buf: &mut Vec<u8>, emit: &mut impl FnMut(&str, &str)) {
    let mut start = 0;
    while let Some(i) = buf[start..].iter().position(|&b| b == b'\n') {
        let line = &buf[start..start + i];
        let line = &line[..line.len().min(MAX_LINE)];
        emit(name, String::from_utf8_lossy(line).trim_end_matches('\r'));
        start += i + 1;
    }
    buf.drain(..start);
    if buf.len() > MAX_LINE {
        // A runaway line without newline: flush it in pieces.
        emit(name, &String::from_utf8_lossy(&buf[..MAX_LINE]));
        buf.drain(..MAX_LINE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("serveslot-sd-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn append(p: &Path, s: &str) {
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .unwrap();
        f.write_all(s.as_bytes()).unwrap();
    }

    #[test]
    fn follows_lines_partials_and_rotation() {
        let d = tmp("follow");
        let log = d.join("plugin.log");
        append(&log, "old line\n");
        let mut f = LogFollower::default();
        f.watch("p", &log);
        let mut got = Vec::new();
        let path = |_: &str| log.clone();
        append(&log, "one\ntw");
        f.poll(path, |n, l| got.push(format!("{n}:{l}")));
        append(&log, "o\nthree\n");
        // Rotate like RotatingLog: rename to .1, start a new file.
        std::fs::rename(&log, d.join("plugin.log.1")).unwrap();
        append(&log, "four\n");
        f.poll(path, |n, l| got.push(format!("{n}:{l}")));
        assert_eq!(got, ["p:one", "p:two", "p:three", "p:four"]);
        let _ = std::fs::remove_dir_all(&d);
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
