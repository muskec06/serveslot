//! `slot.toml` manifests: what a plugin declares before it is ever started.
//!
//! Parsing rejects unknown fields; [`validate_set`] checks a whole set of
//! manifests for conflicts (two plugins claiming the same device, two
//! publishers of one topic) and reports subscribers without a publisher.

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

/// File name of a plugin manifest.
pub const MANIFEST_FILE: &str = "slot.toml";
/// Largest record a topic may carry (bytes).
pub const MAX_RECORD_SIZE: u32 = 64 * 1024 * 1024;
/// Largest ring (record_size x capacity) one topic may allocate.
pub const MAX_RING_BYTES: u64 = 1 << 30;
/// Slot count bounds for an explicit `capacity`.
pub const MIN_CAPACITY: u32 = 2;
pub const MAX_CAPACITY: u32 = 1024;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    /// Executable; a relative path is resolved against the manifest's folder.
    pub exec: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Environment variables for the plugin (D-074). PATH, HOME, TMPDIR and
    /// SERVESLOT_* are the runtime's and cannot be set here.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Refuse to start when the kernel cannot enforce the sandbox
    /// (Landlock, seccomp) instead of running with a warning.
    #[serde(default)]
    pub strict: bool,
    #[serde(default)]
    pub limits: Limits,
    #[serde(default)]
    pub needs: Needs,
    #[serde(default)]
    pub publish: Vec<Topic>,
    #[serde(default)]
    pub subscribe: Vec<Topic>,
    #[serde(default)]
    pub health: Health,
}

/// When a newly installed version counts as healthy (faz-2/04); if it
/// does not, the runtime goes back to the previous version.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Health {
    /// The plugin must complete Hello on its control socket within this
    /// many seconds; 0: not required (plugins that do not use the protocol).
    pub ready_seconds: u32,
    /// The plugin must run this many seconds without a crash.
    pub stable_seconds: u32,
}

impl Default for Health {
    fn default() -> Self {
        Self {
            ready_seconds: 0,
            stable_seconds: 30,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub memory_mb: Option<u32>,
    /// Share of one CPU core, 1..=100.
    pub cpu_percent: Option<u32>,
    /// Most processes and threads at once (Linux: cgroup `pids.max`);
    /// [`DEFAULT_PROCESSES`] when not set.
    pub processes: Option<u32>,
}

/// Process/thread limit of a plugin that does not set `limits.processes`
/// (faz-5/05: a fork bomb stays inside its plugin).
pub const DEFAULT_PROCESSES: u32 = 512;

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    #[serde(default)]
    pub serial: Vec<Serial>,
    #[serde(default)]
    pub i2c: Vec<I2c>,
    #[serde(default)]
    pub gpio: Vec<Gpio>,
    #[serde(default)]
    pub net: Net,
    /// TCP peers (`host:port`) the runtime connects to on the plugin's
    /// behalf; the socket is handed over as an fd.
    #[serde(default)]
    pub connect: Vec<String>,
    /// Extra paths the plugin may read (absolute).
    #[serde(default)]
    pub read: Vec<String>,
    /// Extra paths the plugin may write (absolute).
    #[serde(default)]
    pub write: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Serial {
    pub path: String,
    pub baud: u32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct I2c {
    pub bus: u32,
    pub addresses: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gpio {
    pub chip: String,
    pub lines: Vec<u32>,
    #[serde(default)]
    pub direction: Direction,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Input,
    Output,
}

/// Network access of the plugin's own sockets. `None` (default): no IPv4/
/// IPv6 sockets (seccomp), TCP bind/connect denied (Landlock ABI 4+), empty
/// network namespace when root. `Local` is currently the same as `Open`:
/// loopback-only cannot be enforced yet; prefer `needs.connect`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Net {
    #[default]
    None,
    Local,
    Open,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Topic {
    pub topic: String,
    pub record_size: u32,
    /// Ring slots (a power of two, 2..=1024); only the publisher sets it.
    /// Default: [`serveslot_proto::layout::default_capacity`].
    #[serde(default)]
    pub capacity: Option<u32>,
    /// The publisher waits for the slowest subscriber instead of
    /// overwriting unread records; subscribers can read in place. Only the
    /// publisher sets it.
    #[serde(default)]
    pub lossless: bool,
}

impl Topic {
    /// Slot count of the ring this entry asks for.
    pub fn ring_capacity(&self) -> u32 {
        self.capacity
            .unwrap_or_else(|| serveslot_proto::layout::default_capacity(self.record_size))
    }
}

/// A manifest together with the file it came from.
#[derive(Debug, Clone, PartialEq)]
pub struct Loaded {
    pub file: PathBuf,
    pub manifest: Manifest,
}

impl Loaded {
    /// Folder holding the manifest.
    pub fn dir(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("."))
    }

    /// Absolute or manifest-relative executable path.
    pub fn exec_path(&self) -> PathBuf {
        self.dir().join(&self.manifest.exec)
    }
}

/// An error or warning tied to a file and (when known) a field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diag {
    pub file: PathBuf,
    pub field: String,
    pub message: String,
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.field.is_empty() {
            write!(f, "{}: {}", self.file.display(), self.message)
        } else {
            write!(
                f,
                "{}: {}: {}",
                self.file.display(),
                self.field,
                self.message
            )
        }
    }
}

fn diag(file: &Path, field: impl Into<String>, message: impl Into<String>) -> Diag {
    Diag {
        file: file.to_path_buf(),
        field: field.into(),
        message: message.into(),
    }
}

/// Result of checking a set of manifests.
#[derive(Debug, Default)]
pub struct Report {
    pub loaded: Vec<Loaded>,
    pub errors: Vec<Diag>,
    pub warnings: Vec<Diag>,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Parses manifest text; `file` is used only for messages.
pub fn parse(file: &Path, text: &str) -> Result<Manifest, Diag> {
    toml::from_str::<Manifest>(text).map_err(|e| {
        let line = e
            .span()
            .map(|s| {
                let before = &text.as_bytes()[..s.start.min(text.len())];
                format!(
                    "line {}",
                    before.iter().filter(|&&b| b == b'\n').count() + 1
                )
            })
            .unwrap_or_default();
        diag(file, line, e.message().trim().to_string())
    })
}

/// Field-level checks inside one manifest.
pub fn validate(file: &Path, m: &Manifest) -> Vec<Diag> {
    let mut out = Vec::new();
    if !valid_ident(&m.name) {
        out.push(diag(
            file,
            "name",
            "must be 1-64 chars of a-z, 0-9, '-', starting with a letter",
        ));
    }
    if m.version.trim().is_empty() {
        out.push(diag(file, "version", "must not be empty"));
    }
    if m.exec.trim().is_empty() {
        out.push(diag(file, "exec", "must not be empty"));
    }
    for (k, v) in &m.env {
        let name_ok = k
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
            && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        if !name_ok {
            out.push(diag(
                file,
                format!("env.{k}"),
                "name must be letters, digits and '_', not starting with a digit",
            ));
        } else if matches!(k.as_str(), "PATH" | "HOME" | "TMPDIR") || k.starts_with("SERVESLOT_") {
            out.push(diag(file, format!("env.{k}"), "is set by the runtime"));
        }
        if v.contains('\0') {
            out.push(diag(file, format!("env.{k}"), "value must not contain NUL"));
        }
    }
    if m.health.ready_seconds > 3600 || m.health.stable_seconds > 3600 {
        out.push(diag(file, "health", "seconds must be <= 3600"));
    }
    if m.limits.memory_mb == Some(0) {
        out.push(diag(file, "limits.memory_mb", "must be > 0"));
    }
    if m.limits.processes == Some(0) {
        out.push(diag(file, "limits.processes", "must be > 0"));
    }
    if let Some(c) = m.limits.cpu_percent {
        if !(1..=100).contains(&c) {
            out.push(diag(file, "limits.cpu_percent", "must be 1..=100"));
        }
    }
    for (key, list) in [("read", &m.needs.read), ("write", &m.needs.write)] {
        for (i, p) in list.iter().enumerate() {
            // Absolute for this system (`C:\...` on Windows), no `..`.
            let path = std::path::Path::new(p);
            if !path.is_absolute()
                || path
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
            {
                out.push(diag(
                    file,
                    format!("needs.{key}[{i}]"),
                    format!("{p:?} must be an absolute path without '..'"),
                ));
            }
        }
    }
    for (i, a) in m.needs.connect.iter().enumerate() {
        let ok = a
            .rsplit_once(':')
            .is_some_and(|(h, p)| !h.is_empty() && p.parse::<u16>().is_ok_and(|p| p > 0));
        if !ok {
            out.push(diag(
                file,
                format!("needs.connect[{i}]"),
                format!("{a:?} must be host:port"),
            ));
        }
    }
    let mut seen = Vec::new();
    for (i, s) in m.needs.serial.iter().enumerate() {
        let f = format!("needs.serial[{i}]");
        if !s.path.starts_with("/dev/") {
            out.push(diag(file, format!("{f}.path"), "must be under /dev/"));
        }
        if s.baud == 0 {
            out.push(diag(file, format!("{f}.baud"), "must be > 0"));
        }
        if seen.contains(&&s.path) {
            out.push(diag(
                file,
                format!("{f}.path"),
                format!("{} listed twice", s.path),
            ));
        }
        seen.push(&s.path);
    }
    for (i, b) in m.needs.i2c.iter().enumerate() {
        let f = format!("needs.i2c[{i}]");
        if b.addresses.is_empty() {
            out.push(diag(file, format!("{f}.addresses"), "must not be empty"));
        }
        for a in &b.addresses {
            if *a > 0x7f {
                out.push(diag(
                    file,
                    format!("{f}.addresses"),
                    format!("0x{a:x} is not a 7-bit address"),
                ));
            }
        }
    }
    for (i, g) in m.needs.gpio.iter().enumerate() {
        let f = format!("needs.gpio[{i}]");
        if g.chip.is_empty() || g.chip.contains('/') {
            out.push(diag(
                file,
                format!("{f}.chip"),
                "must be a chip name like gpiochip0",
            ));
        }
        if g.lines.is_empty() {
            out.push(diag(file, format!("{f}.lines"), "must not be empty"));
        }
    }
    for (kind, topics) in [("publish", &m.publish), ("subscribe", &m.subscribe)] {
        let mut names = Vec::new();
        for (i, t) in topics.iter().enumerate() {
            let f = format!("{kind}[{i}]");
            if !valid_topic(&t.topic) {
                out.push(diag(
                    file,
                    format!("{f}.topic"),
                    "must be 1-128 chars of a-z, 0-9, '-', '_', '/'",
                ));
            }
            if t.record_size == 0 || t.record_size > MAX_RECORD_SIZE {
                out.push(diag(
                    file,
                    format!("{f}.record_size"),
                    format!("must be 1..={MAX_RECORD_SIZE}"),
                ));
            }
            if let Some(c) = t.capacity {
                if kind == "subscribe" {
                    out.push(diag(
                        file,
                        format!("{f}.capacity"),
                        "only the publisher sets capacity",
                    ));
                } else if !c.is_power_of_two() || !(MIN_CAPACITY..=MAX_CAPACITY).contains(&c) {
                    out.push(diag(
                        file,
                        format!("{f}.capacity"),
                        format!("must be a power of two in {MIN_CAPACITY}..={MAX_CAPACITY}"),
                    ));
                }
            }
            if t.lossless && kind == "subscribe" {
                out.push(diag(
                    file,
                    format!("{f}.lossless"),
                    "only the publisher sets lossless",
                ));
            }
            if u64::from(t.record_size) * u64::from(t.ring_capacity()) > MAX_RING_BYTES {
                out.push(diag(
                    file,
                    format!("{f}.record_size"),
                    format!(
                        "ring of {} x {} bytes exceeds {} MiB; set a smaller capacity",
                        t.ring_capacity(),
                        t.record_size,
                        MAX_RING_BYTES >> 20
                    ),
                ));
            }
            if names.contains(&&t.topic) {
                out.push(diag(
                    file,
                    format!("{f}.topic"),
                    format!("{} listed twice", t.topic),
                ));
            }
            names.push(&t.topic);
        }
    }
    out
}

fn valid_ident(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn valid_topic(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '/'))
}

/// Cross-manifest checks: names, device claims and topics.
pub fn validate_set(set: &[Loaded]) -> (Vec<Diag>, Vec<Diag>) {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    // Claimed resource -> (file, field) of the first claimant.
    let mut claims: BTreeMap<String, (PathBuf, String)> = BTreeMap::new();
    let mut claim = |key: String, file: &Path, field: String, errors: &mut Vec<Diag>| {
        if let Some((first, _)) = claims.get(&key) {
            errors.push(diag(
                file,
                field,
                format!("{key} already claimed by {}", first.display()),
            ));
        } else {
            claims.insert(key, (file.to_path_buf(), field));
        }
    };
    for l in set {
        let (f, m) = (l.file.as_path(), &l.manifest);
        claim(
            format!("plugin name '{}'", m.name),
            f,
            "name".into(),
            &mut errors,
        );
        for (i, s) in m.needs.serial.iter().enumerate() {
            claim(
                format!("serial port {}", s.path),
                f,
                format!("needs.serial[{i}].path"),
                &mut errors,
            );
        }
        for (i, b) in m.needs.i2c.iter().enumerate() {
            for a in &b.addresses {
                claim(
                    format!("i2c bus {} address 0x{a:02x}", b.bus),
                    f,
                    format!("needs.i2c[{i}].addresses"),
                    &mut errors,
                );
            }
        }
        for (i, g) in m.needs.gpio.iter().enumerate() {
            for line in &g.lines {
                claim(
                    format!("gpio {} line {line}", g.chip),
                    f,
                    format!("needs.gpio[{i}].lines"),
                    &mut errors,
                );
            }
        }
        for (i, t) in m.publish.iter().enumerate() {
            claim(
                format!("publisher of topic {}", t.topic),
                f,
                format!("publish[{i}].topic"),
                &mut errors,
            );
        }
    }
    for l in set {
        for (i, s) in l.manifest.subscribe.iter().enumerate() {
            let field = format!("subscribe[{i}]");
            match publisher(set, &s.topic) {
                None => warnings.push(diag(
                    &l.file,
                    format!("{field}.topic"),
                    format!("no plugin publishes {}", s.topic),
                )),
                Some((p, size)) if size != s.record_size => errors.push(diag(
                    &l.file,
                    format!("{field}.record_size"),
                    format!(
                        "{} but publisher {} uses {size}",
                        s.record_size,
                        p.file.display()
                    ),
                )),
                Some(_) => {}
            }
        }
    }
    (errors, warnings)
}

fn publisher<'a>(set: &'a [Loaded], topic: &str) -> Option<(&'a Loaded, u32)> {
    set.iter().find_map(|l| {
        l.manifest
            .publish
            .iter()
            .find(|t| t.topic == topic)
            .map(|t| (l, t.record_size))
    })
}

/// Manifest files in `dir`: `dir/slot.toml` and `dir/*/slot.toml`, and for
/// installed slots (crate::install) the one of the `current` version, with
/// the link resolved so a later link change cannot swap files under a
/// running plugin. Sorted.
pub fn discover(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let top = dir.join(MANIFEST_FILE);
    if top.is_file() {
        files.push(top);
    }
    for entry in std::fs::read_dir(dir)? {
        let sub = entry?.path();
        if let Some(cur) = crate::install::current_dir(&sub) {
            files.push(std::fs::canonicalize(cur.join(MANIFEST_FILE))?);
            continue;
        }
        let p = sub.join(MANIFEST_FILE);
        if p.is_file() {
            files.push(p);
        }
    }
    files.sort();
    Ok(files)
}

/// Reads, parses and validates one manifest (no cross-manifest checks).
pub fn load(file: &Path) -> Result<Loaded, Vec<Diag>> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| vec![diag(file, "", format!("cannot read: {e}"))])?;
    let manifest = parse(file, &text).map_err(|d| vec![d])?;
    let errs = validate(file, &manifest);
    if !errs.is_empty() {
        return Err(errs);
    }
    Ok(Loaded {
        file: file.to_path_buf(),
        manifest,
    })
}

/// Loads and checks every manifest in `dir`.
pub fn check_dir(dir: &Path) -> Report {
    let mut report = Report::default();
    let files = match discover(dir) {
        Ok(f) => f,
        Err(e) => {
            report
                .errors
                .push(diag(dir, "", format!("cannot read folder: {e}")));
            return report;
        }
    };
    if files.is_empty() {
        report
            .errors
            .push(diag(dir, "", format!("no {MANIFEST_FILE} found")));
    }
    for file in files {
        match load(&file) {
            Ok(l) => report.loaded.push(l),
            Err(errs) => report.errors.extend(errs),
        }
    }
    let (errors, warnings) = validate_set(&report.loaded);
    report.errors.extend(errors);
    report.warnings.extend(warnings);
    for l in &report.loaded {
        if !l.exec_path().is_file() {
            report.warnings.push(diag(
                &l.file,
                "exec",
                format!("{} does not exist yet", l.exec_path().display()),
            ));
        }
    }
    report
}

/// The manifests of `report` that can run together: those that loaded,
/// minus any that a cross-manifest check (`validate_set`) refuses, which
/// are returned with the reasons (faz-8/06e P3: one broken slot must not
/// stop the others).
pub fn usable(report: Report) -> (Vec<Loaded>, Vec<Diag>) {
    let Report {
        mut loaded,
        mut errors,
        ..
    } = report;
    loop {
        let (errs, _) = validate_set(&loaded);
        if errs.is_empty() {
            break;
        }
        loaded.retain(|l| !errs.iter().any(|e| e.file == l.file));
        errors.extend(errs);
    }
    (loaded, errors)
}

/// Human-readable one-block summary of a manifest.
pub fn summary(l: &Loaded) -> String {
    let m = &l.manifest;
    let mut s = format!("{} {}  ({})\n", m.name, m.version, l.file.display());
    s += &format!("  exec     {}", m.exec);
    for a in &m.args {
        s += &format!(" {a}");
    }
    s += "\n";
    let mem = m.limits.memory_mb.map_or("-".into(), |v| format!("{v} MB"));
    let cpu = m.limits.cpu_percent.map_or("-".into(), |v| format!("{v}%"));
    let procs = m.limits.processes.unwrap_or(DEFAULT_PROCESSES);
    s += &format!("  limits   memory {mem}, cpu {cpu}, processes {procs}\n");
    let mut needs = Vec::new();
    for x in &m.needs.serial {
        needs.push(format!("serial {}@{}", x.path, x.baud));
    }
    for x in &m.needs.i2c {
        let addrs: Vec<String> = x.addresses.iter().map(|a| format!("0x{a:02x}")).collect();
        needs.push(format!("i2c-{} [{}]", x.bus, addrs.join(",")));
    }
    for x in &m.needs.gpio {
        let lines: Vec<String> = x.lines.iter().map(u32::to_string).collect();
        needs.push(format!("gpio {} [{}]", x.chip, lines.join(",")));
    }
    for a in &m.needs.connect {
        needs.push(format!("connect {a}"));
    }
    for p in &m.needs.read {
        needs.push(format!("read {p}"));
    }
    for p in &m.needs.write {
        needs.push(format!("write {p}"));
    }
    needs.push(format!("net {:?}", m.needs.net).to_lowercase());
    s += &format!("  needs    {}\n", needs.join("; "));
    let topics = |v: &[Topic]| {
        if v.is_empty() {
            "-".to_string()
        } else {
            v.iter()
                .map(|t| format!("{} ({} B)", t.topic, t.record_size))
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    s += &format!("  publish  {}\n", topics(&m.publish));
    s += &format!("  subscribe {}\n", topics(&m.subscribe));
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
name = "meter"
version = "0.1.0"
exec = "bin/meter"
args = ["--fast"]

[limits]
memory_mb = 16
cpu_percent = 20

[needs]
net = "local"
serial = [{ path = "/dev/ttyUSB0", baud = 9600 }]
i2c = [{ bus = 1, addresses = [0x48, 0x49] }]
gpio = [{ chip = "gpiochip0", lines = [17], direction = "output" }]

[[publish]]
topic = "meter/raw"
record_size = 64
"#;

    #[test]
    fn zero_processes_is_error() {
        let t = "name = \"t\"\nversion = \"1\"\nexec = \"x\"\n[limits]\nprocesses = 0\n";
        let m = parse(p(), t).unwrap();
        assert!(validate(p(), &m)
            .iter()
            .any(|d| d.to_string().contains("limits.processes")));
        let ok = parse(p(), &t.replace("= 0", "= 64")).unwrap();
        assert_eq!(ok.limits.processes, Some(64));
        assert!(validate(p(), &ok).is_empty());
    }

    fn p() -> &'static Path {
        Path::new("a/slot.toml")
    }

    fn loaded(file: &str, text: &str) -> Loaded {
        Loaded {
            file: file.into(),
            manifest: parse(Path::new(file), text).unwrap(),
        }
    }

    fn topics(publish: &str, subscribe: &str) -> Vec<String> {
        let text = format!(
            "name = \"t\"\nversion = \"1\"\nexec = \"x\"\npublish = [{publish}]\nsubscribe = [{subscribe}]\n"
        );
        validate(p(), &parse(p(), &text).unwrap())
            .iter()
            .map(|d| d.to_string())
            .collect()
    }

    #[test]
    fn large_records_and_capacity() {
        // 6 MiB frames with 4 slots: allowed (E-1, Serveslot).
        assert!(topics("{ topic = \"v\", record_size = 6291456, capacity = 4 }", "").is_empty());
        // Default capacity (8) for a large record.
        assert!(topics("{ topic = \"v\", record_size = 1048576 }", "").is_empty());
        let e = topics("{ topic = \"v\", record_size = 67108865 }", "");
        assert!(e.iter().any(|d| d.contains("record_size")), "{e:?}");
        let e = topics("{ topic = \"v\", record_size = 64, capacity = 3 }", "");
        assert!(e.iter().any(|d| d.contains("power of two")), "{e:?}");
        let e = topics("{ topic = \"v\", record_size = 64, capacity = 2048 }", "");
        assert!(e.iter().any(|d| d.contains("capacity")), "{e:?}");
        let e = topics("", "{ topic = \"v\", record_size = 64, capacity = 8 }");
        assert!(e.iter().any(|d| d.contains("only the publisher")), "{e:?}");
        assert!(topics("{ topic = \"v\", record_size = 64, lossless = true }", "").is_empty());
        let e = topics("", "{ topic = \"v\", record_size = 64, lossless = true }");
        assert!(e.iter().any(|d| d.contains("lossless")), "{e:?}");
        // 64 MiB x 32 slots = 2 GiB: over the ring limit.
        let e = topics(
            "{ topic = \"v\", record_size = 67108864, capacity = 32 }",
            "",
        );
        assert!(e.iter().any(|d| d.contains("exceeds")), "{e:?}");
    }

    #[test]
    fn parses_full_manifest() {
        let m = parse(p(), GOOD).unwrap();
        assert_eq!(m.name, "meter");
        assert_eq!(m.needs.net, Net::Local);
        assert_eq!(m.needs.i2c[0].addresses, vec![0x48, 0x49]);
        assert_eq!(m.publish[0].record_size, 64);
        assert_eq!(m.needs.gpio[0].direction, Direction::Output);
        assert!(validate(p(), &m).is_empty());
    }

    #[test]
    fn minimal_manifest_defaults() {
        let m = parse(p(), "name='x'\nversion='1'\nexec='x'\n").unwrap();
        assert_eq!(m.needs.net, Net::None);
        assert!(m.needs.serial.is_empty() && m.publish.is_empty());
    }

    #[test]
    fn unknown_field_names_file_and_field() {
        let e = parse(p(), "name='x'\nversion='1'\nexec='x'\ncolour='red'\n").unwrap_err();
        let s = e.to_string();
        assert!(s.contains("a/slot.toml"), "{s}");
        assert!(s.contains("colour"), "{s}");
        assert!(s.contains("line 4"), "{s}");
    }

    #[test]
    fn env_names_are_checked_and_runtime_ones_refused() {
        let t = "name='x'\nversion='1'\nexec='x'\n[env]\nMQTT_HOST='b'\n_X1='y'\n";
        let m = parse(p(), t).unwrap();
        assert_eq!(m.env["MQTT_HOST"], "b");
        assert!(validate(p(), &m).is_empty());
        for bad in ["PATH", "HOME", "SERVESLOT_PLUGIN", "1X", "A-B"] {
            let t = format!("name='x'\nversion='1'\nexec='x'\n[env]\n\"{bad}\"='v'\n");
            let m = parse(p(), &t).unwrap();
            let errs = validate(p(), &m);
            assert_eq!(errs.len(), 1, "{bad}: {errs:?}");
            assert!(
                errs[0].to_string().contains(&format!("env.{bad}")),
                "{}",
                errs[0]
            );
        }
    }

    #[test]
    fn unknown_nested_field_is_error() {
        let t = "name='x'\nversion='1'\nexec='x'\n[needs]\nusb = true\n";
        assert!(parse(p(), t).unwrap_err().to_string().contains("usb"));
    }

    #[test]
    fn connect_entries_must_be_host_port() {
        let t = "name='x'\nversion='1'\nexec='x'\n[needs]\nconnect=['broker:1883','nope','h:0']\n";
        let d = validate(p(), &parse(p(), t).unwrap());
        let s: String = d.iter().map(ToString::to_string).collect();
        assert!(s.contains("connect[1]") && s.contains("connect[2]"), "{s}");
        assert!(!s.contains("connect[0]"), "{s}");
    }

    #[test]
    fn bad_net_value_is_error() {
        let t = "name='x'\nversion='1'\nexec='x'\n[needs]\nnet='wifi'\n";
        assert!(parse(p(), t).unwrap_err().to_string().contains("wifi"));
    }

    #[test]
    fn field_errors_name_the_field() {
        let t = r#"
name = "Bad Name"
version = ""
exec = "x"
[limits]
cpu_percent = 150
[needs]
serial = [{ path = "ttyS0", baud = 0 }]
i2c = [{ bus = 1, addresses = [0x80] }]
[[publish]]
topic = "A B"
record_size = 0
"#;
        let fields: Vec<String> = validate(p(), &parse(p(), t).unwrap())
            .into_iter()
            .map(|d| d.field)
            .collect();
        for f in [
            "name",
            "version",
            "limits.cpu_percent",
            "needs.serial[0].path",
            "needs.serial[0].baud",
            "needs.i2c[0].addresses",
            "publish[0].topic",
            "publish[0].record_size",
        ] {
            assert!(fields.iter().any(|x| x == f), "missing {f} in {fields:?}");
        }
    }

    #[test]
    fn same_serial_port_twice_is_error() {
        let a = loaded("a/slot.toml", GOOD);
        let b = loaded(
            "b/slot.toml",
            "name='other'\nversion='1'\nexec='x'\n[needs]\nserial=[{path='/dev/ttyUSB0',baud=115200}]\n",
        );
        let (errors, _) = validate_set(&[a, b]);
        assert_eq!(errors.len(), 1, "{errors:?}");
        let s = errors[0].to_string();
        assert!(s.starts_with("b/slot.toml: needs.serial[0].path"), "{s}");
        assert!(s.contains("a/slot.toml"), "{s}");
    }

    #[test]
    fn i2c_gpio_and_name_conflicts() {
        let a = loaded("a/slot.toml", GOOD);
        let b = loaded(
            "b/slot.toml",
            "name='meter'\nversion='1'\nexec='x'\n[needs]\ni2c=[{bus=1,addresses=[0x49]}]\ngpio=[{chip='gpiochip0',lines=[17]}]\n",
        );
        let (errors, _) = validate_set(&[a, b]);
        let fields: Vec<&str> = errors.iter().map(|d| d.field.as_str()).collect();
        assert_eq!(
            fields,
            ["name", "needs.i2c[0].addresses", "needs.gpio[0].lines"]
        );
    }

    #[test]
    fn different_i2c_bus_is_fine() {
        let a = loaded("a/slot.toml", GOOD);
        let b = loaded(
            "b/slot.toml",
            "name='b'\nversion='1'\nexec='x'\n[needs]\ni2c=[{bus=2,addresses=[0x48]}]\n",
        );
        assert!(validate_set(&[a, b]).0.is_empty());
    }

    #[test]
    fn two_publishers_is_error_subscriber_without_publisher_warns() {
        let a = loaded("a/slot.toml", GOOD);
        let b = loaded(
            "b/slot.toml",
            "name='b'\nversion='1'\nexec='x'\npublish=[{topic='meter/raw',record_size=64}]\nsubscribe=[{topic='nobody',record_size=8}]\n",
        );
        let (errors, warnings) = validate_set(&[a, b]);
        assert_eq!(errors.len(), 1);
        assert_eq!(errors[0].field, "publish[0].topic");
        assert_eq!(warnings.len(), 1);
        assert_eq!(warnings[0].field, "subscribe[0].topic");
    }

    #[test]
    fn record_size_mismatch_is_error() {
        let a = loaded("a/slot.toml", GOOD);
        let b = loaded(
            "b/slot.toml",
            "name='b'\nversion='1'\nexec='x'\nsubscribe=[{topic='meter/raw',record_size=32}]\n",
        );
        let (errors, warnings) = validate_set(&[a, b]);
        assert!(warnings.is_empty());
        assert_eq!(errors[0].field, "subscribe[0].record_size");
    }

    #[test]
    fn summary_mentions_devices() {
        let s = summary(&loaded("a/slot.toml", GOOD));
        assert!(s.contains("serial /dev/ttyUSB0@9600"), "{s}");
        assert!(s.contains("i2c-1 [0x48,0x49]"), "{s}");
        assert!(s.contains("net local"), "{s}");
    }
}
