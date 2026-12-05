//! Size-bounded rotating log: `<file>` plus one previous `<file>.1`, and an
//! optional per-line hook ([`LineSink`]) fed from the same pipe.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Longest line handed to a [`LineSink`]; longer lines arrive in pieces.
pub const MAX_LINE: usize = 8 * 1024;

/// Receives every complete line a plugin writes to stdout/stderr, with the
/// plugin's name, as it is written (the file log is kept as well). Lines
/// are lossily decoded as UTF-8, without the newline or a trailing `\r`.
/// Called from the plugin's log thread: keep it short and non-blocking.
#[derive(Clone)]
pub struct LineSink(pub Arc<LineFn>);

/// `(plugin name, line)`.
pub type LineFn = dyn Fn(&str, &str) + Send + Sync;

impl LineSink {
    pub fn new(f: impl Fn(&str, &str) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
}

impl fmt::Debug for LineSink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LineSink")
    }
}

/// Splits a byte stream into lines for one plugin's [`LineSink`].
struct Lines {
    name: String,
    sink: LineSink,
    partial: Vec<u8>,
}

impl Lines {
    fn feed(&mut self, mut buf: &[u8]) {
        while let Some(i) = buf.iter().position(|&b| b == b'\n') {
            self.partial.extend_from_slice(&buf[..i]);
            self.flush();
            buf = &buf[i + 1..];
        }
        self.partial.extend_from_slice(buf);
        while self.partial.len() > MAX_LINE {
            // A runaway line without newline: hand it out in pieces.
            let rest = self.partial.split_off(MAX_LINE);
            self.flush();
            self.partial = rest;
        }
    }

    /// Hands out `partial` (in `MAX_LINE` pieces if longer) and clears it.
    fn flush(&mut self) {
        let mut rest = &self.partial[..];
        loop {
            let (piece, tail) = rest.split_at(rest.len().min(MAX_LINE));
            (self.sink.0)(
                &self.name,
                String::from_utf8_lossy(piece).trim_end_matches('\r'),
            );
            rest = tail;
            if rest.is_empty() {
                break;
            }
        }
        self.partial.clear();
    }
}

pub struct RotatingLog {
    path: PathBuf,
    max_bytes: u64,
    file: File,
    written: u64,
}

impl RotatingLog {
    pub fn open(path: &Path, max_bytes: u64) -> io::Result<Self> {
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let written = file.metadata()?.len();
        Ok(Self {
            path: path.to_path_buf(),
            max_bytes: max_bytes.max(1),
            file,
            written,
        })
    }

    pub fn write_all(&mut self, mut buf: &[u8]) -> io::Result<()> {
        while !buf.is_empty() {
            if self.written >= self.max_bytes {
                self.rotate()?;
            }
            let room = (self.max_bytes - self.written) as usize;
            let n = room.min(buf.len());
            self.file.write_all(&buf[..n])?;
            self.written += n as u64;
            buf = &buf[n..];
        }
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        let mut old = self.path.clone().into_os_string();
        old.push(".1");
        fs::rename(&self.path, &old)?;
        self.file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        self.written = 0;
        Ok(())
    }

    /// Copies `src` into the log until EOF; with `sink`, also hands every
    /// line to it under `name` (a last line without newline at EOF too).
    pub fn pump(mut self, mut src: impl Read, sink: Option<(&str, LineSink)>) {
        let mut lines = sink.map(|(name, sink)| Lines {
            name: name.to_string(),
            sink,
            partial: Vec::new(),
        });
        let mut file_ok = true;
        let mut buf = [0u8; 4096];
        loop {
            match src.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    // After a write error keep draining so the plugin never
                    // blocks on a full pipe (and the sink still gets lines).
                    file_ok = file_ok && self.write_all(&buf[..n]).is_ok();
                    if let Some(l) = &mut lines {
                        l.feed(&buf[..n]);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        if let Some(l) = &mut lines {
            if !l.partial.is_empty() {
                l.flush();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_at_limit_and_keeps_one_old_file() {
        let dir = std::env::temp_dir().join(format!("serveslot-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("plugin.log");
        let log = RotatingLog::open(&p, 10).unwrap();
        log.pump(&b"0123456789abcdefghijXYZ"[..], None);
        assert_eq!(fs::read(&p).unwrap(), b"XYZ");
        assert_eq!(fs::read(dir.join("plugin.log.1")).unwrap(), b"abcdefghij");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn sink_gets_lines_partials_long_lines_and_tail() {
        use std::sync::Mutex;
        let dir = std::env::temp_dir().join(format!("serveslot-sink-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let p = dir.join("plugin.log");
        let got = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let g = Arc::clone(&got);
        let sink = LineSink::new(move |n, l| g.lock().unwrap().push((n.into(), l.into())));
        // A reader that returns one byte at a time splits every line.
        struct Bytes<'a>(&'a [u8]);
        impl Read for Bytes<'_> {
            fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
                let Some((&x, rest)) = self.0.split_first() else {
                    return Ok(0);
                };
                b[0] = x;
                self.0 = rest;
                Ok(1)
            }
        }
        let long = "x".repeat(MAX_LINE + 5);
        let input = format!("one\r\ntwo\n{long}\ntail");
        RotatingLog::open(&p, 1 << 20)
            .unwrap()
            .pump(Bytes(input.as_bytes()), Some(("p", sink)));
        let got = got.lock().unwrap();
        let lines: Vec<&str> = got.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(lines, ["one", "two", &long[..MAX_LINE], "xxxxx", "tail"]);
        assert!(got.iter().all(|(n, _)| n == "p"));
        assert_eq!(fs::read_to_string(&p).unwrap(), input);
        fs::remove_dir_all(&dir).unwrap();
    }
}
