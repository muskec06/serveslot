//! Process supervisor: starts plugins, watches them and restarts only the
//! one that crashed.
//!
//! Every plugin runs in its own session (process group). The runtime treats
//! the group as the plugin: when the plugin's main process exits, whatever is
//! left in its group is killed, so no orphans survive. Plugins also get
//! `PR_SET_PDEATHSIG=SIGKILL`, so they die if the runtime is killed.

use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustix::process::Signal;
use rustix::process::{Pid, WaitOptions};

use crate::bus::Bus;
use crate::control::{self, Grants};
use crate::devices::{self, DeviceProvider, KernelDevices};
use crate::limits::{self, Mode, Prepared};
use crate::logfile::{LineSink, RotatingLog};
use crate::manifest::{Loaded, Net};

/// Supervisor settings.
#[derive(Debug, Clone)]
pub struct Config {
    /// Per-plugin working folders and logs live under `<state_dir>/<name>/`.
    pub state_dir: PathBuf,
    pub log_max_bytes: u64,
    pub backoff_initial: Duration,
    pub backoff_max: Duration,
    /// Consecutive failures after which a plugin is left stopped.
    pub max_failures: u32,
    /// A run at least this long resets the failure counter.
    pub stable_after: Duration,
    /// Time between SIGTERM and SIGKILL on shutdown.
    pub stop_grace: Duration,
    /// Try cgroup v2 before falling back to rlimits.
    pub cgroup: bool,
    /// Give each plugin a private, nearly empty `/dev` (mount namespace).
    pub hide_dev: bool,
    /// User the plugins run as.
    pub run_as: RunAs,
    /// Landlock + seccomp + network namespace (see [`crate::sandbox`]).
    pub sandbox: bool,
    /// Optional hook that also receives every plugin output line (the file
    /// log stays); serveslotd forwards them to journald.
    pub line_sink: Option<LineSink>,
}

/// User plugins run as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunAs {
    /// `nobody` (65534) when the runtime is root, else the runtime's user.
    Auto,
    /// The runtime's own user.
    Same,
    User {
        uid: u32,
        gid: u32,
    },
}

/// Sandboxing actually in effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Isolation {
    pub dev_hidden: bool,
    /// `Some(uid)` when plugins run as another user.
    pub uid: Option<u32>,
    /// Sandbox features in effect (all off when `Config::sandbox` is false).
    pub sandbox: crate::sandbox::Support,
    /// `net = "none"` plugins get an empty network namespace.
    pub netns: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            state_dir: PathBuf::from("/var/lib/serveslot"),
            log_max_bytes: 256 * 1024,
            backoff_initial: Duration::from_millis(100),
            backoff_max: Duration::from_secs(30),
            max_failures: 5,
            stable_after: Duration::from_secs(10),
            stop_grace: Duration::from_secs(5),
            cgroup: true,
            hide_dev: true,
            run_as: RunAs::Auto,
            sandbox: true,
            line_sink: None,
        }
    }
}

/// How a plugin process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    Signal(i32),
    /// Killed by the kernel for exceeding its cgroup memory limit.
    OutOfMemory,
}

impl Exit {
    pub fn is_failure(self) -> bool {
        self != Exit::Code(0)
    }
}

/// Lifecycle state of one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Running {
        pid: u32,
    },
    /// Waiting to be restarted.
    Backoff,
    /// Exited with code 0; not restarted.
    Done,
    /// Too many consecutive failures, or it could not be started.
    Failed(String),
    Stopped,
}

/// Snapshot for status queries and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub name: String,
    pub state: State,
    pub restarts: u32,
    pub last_exit: Option<Exit>,
}

struct Slot {
    loaded: Loaded,
    prepared: Prepared,
    state: State,
    /// Main pid (= process group id) while running.
    pid: Option<Pid>,
    started: Instant,
    restart_at: Option<Instant>,
    failures: u32,
    restarts: u32,
    last_exit: Option<Exit>,
    oom_before: u64,
    /// Groups of exited instances whose leftovers are still being reaped.
    dead_groups: Vec<Pid>,
    /// Set by the control thread once the current instance said Hello.
    ready: Arc<AtomicBool>,
    /// A newly installed version on probation (faz-2/04).
    trial: Option<Trial>,
}

/// Probation of a new version: if it is not healthy by its manifest's
/// [`Health`](crate::manifest::Health), `old` is restored.
struct Trial {
    since: Instant,
    restarts_before: u32,
    old: Loaded,
}

/// Points the slot's `current` back at `keep` (the version that runs) and
/// records why in the slot's status file; returns a log line.
fn back_to(slot_dir: &Path, keep: &Loaded, bad: &Path, event: &str, why: &str) -> String {
    let keep_dir = keep.file.parent().and_then(Path::file_name);
    let bad_ver = bad
        .parent()
        .and_then(Path::file_name)
        .map(|v| v.to_string_lossy().into_owned())
        .unwrap_or_default();
    let res = keep_dir
        .and_then(|v| v.to_str())
        .ok_or("version folder name".to_string())
        .and_then(|v| {
            crate::install::rollback(slot_dir, v)?;
            crate::install::write_status(slot_dir, event, &bad_ver, v, why)
        });
    match res {
        Ok(()) => format!(
            "{}: current -> {} ({event})",
            slot_dir.display(),
            keep.manifest.version
        ),
        Err(e) => format!("{}: cannot restore current: {e}", slot_dir.display()),
    }
}

pub struct Supervisor {
    cfg: Config,
    mode: Mode,
    bus: Arc<Bus>,
    devices: Arc<dyn DeviceProvider>,
    isolation: Isolation,
    slots: Vec<Slot>,
    /// Installed manifests that could not be applied (reported once).
    rejected: Vec<PathBuf>,
}

impl Supervisor {
    /// Prepares state folders and limits; does not start anything yet.
    /// Returns the supervisor and any warnings (e.g. the limit fallback).
    pub fn new(cfg: Config, plugins: Vec<Loaded>) -> io::Result<(Self, Vec<String>)> {
        Self::with_devices(cfg, plugins, Arc::new(KernelDevices))
    }

    /// Like [`new`](Self::new) with a custom device provider (e.g. fakes).
    pub fn with_devices(
        cfg: Config,
        plugins: Vec<Loaded>,
        devices: Arc<dyn DeviceProvider>,
    ) -> io::Result<(Self, Vec<String>)> {
        protect_from_oom_killer();
        let (errors, _) = crate::manifest::validate_set(&plugins);
        if !errors.is_empty() {
            let list: Vec<String> = errors.iter().map(ToString::to_string).collect();
            return Err(io::Error::new(io::ErrorKind::InvalidInput, list.join("; ")));
        }
        let mut warnings = Vec::new();
        let isolation = Isolation {
            dev_hidden: cfg.hide_dev
                && {
                    let ok = probe_mount_namespace();
                    if !ok {
                        warnings.push(
                        "cannot create mount namespaces (needs root/CAP_SYS_ADMIN); plugins can see /dev"
                            .to_string(),
                    );
                    }
                    ok
                },
            uid: match cfg.run_as {
                RunAs::Same => None,
                RunAs::User { uid, .. } => Some(uid),
                RunAs::Auto => rustix::process::getuid().is_root().then_some(NOBODY),
            },
            sandbox: if cfg.sandbox {
                crate::sandbox::probe()
            } else {
                crate::sandbox::Support::default()
            },
            netns: cfg.sandbox && probe_net_namespace(),
        };
        if cfg.sandbox {
            let s = isolation.sandbox;
            if s.landlock_abi == 0 {
                warnings.push("Landlock unavailable: plugins can read and write any file their user can (strict plugins will not start)".into());
            }
            if !s.seccomp {
                warnings.push(
                    "seccomp unavailable: no system call filter (strict plugins will not start)"
                        .into(),
                );
            }
        }
        // Orphans of plugins are re-parented to us, so we can reap them.
        if let Err(e) = rustix::process::set_child_subreaper(Some(rustix::process::getpid())) {
            warnings.push(format!("cannot become child subreaper: {e}"));
        }
        let wants_limits = plugins.iter().any(|l| {
            l.manifest.limits.memory_mb.is_some() || l.manifest.limits.cpu_percent.is_some()
        });
        let (mode, why) = if wants_limits {
            limits::detect(cfg.cgroup)
        } else {
            (Mode::Rlimit, None)
        };
        if let Some(why) = why {
            warnings.push(format!(
                "cgroup v2 unavailable ({why}); memory limited with RLIMIT_DATA, cpu limits not enforced"
            ));
        }
        let bus = Arc::new(Bus::from_manifests(&plugins)?);
        let mut sup = Self {
            cfg,
            mode,
            bus,
            devices,
            isolation,
            slots: Vec::new(),
            rejected: Vec::new(),
        };
        for loaded in plugins {
            let slot = sup.new_slot(loaded)?;
            sup.slots.push(slot);
        }
        Ok((sup, warnings))
    }

    /// State folder and limits for a plugin that is not started yet.
    fn new_slot(&self, loaded: Loaded) -> io::Result<Slot> {
        let name = loaded.manifest.name.clone();
        let work = self.cfg.state_dir.join(&name).join("work");
        fs::create_dir_all(&work)?;
        if let Some(uid) = self.isolation.uid {
            let gid = run_as_gid(self.cfg.run_as);
            rustix::fs::chown(
                &work,
                Some(rustix::process::Uid::from_raw(uid)),
                Some(rustix::process::Gid::from_raw(gid)),
            )?;
        }
        let prepared = limits::prepare(&self.mode, &name, &loaded.manifest.limits)
            .map_err(|e| io::Error::other(format!("{name}: limits: {e}")))?;
        Ok(Slot {
            loaded,
            prepared,
            state: State::Stopped,
            pid: None,
            started: Instant::now(),
            restart_at: None,
            failures: 0,
            restarts: 0,
            last_exit: None,
            oom_before: 0,
            dead_groups: Vec::new(),
            ready: Arc::default(),
            trial: None,
        })
    }

    /// Whether `l` can join the running set in place of slot `skip`:
    /// cross-manifest checks, and its topics must already exist with the
    /// same record size (shared rings cannot be resized under readers).
    fn compatible(&self, l: &Loaded, skip: Option<usize>) -> Result<(), String> {
        let mut set: Vec<Loaded> = (0..self.slots.len())
            .filter(|i| Some(*i) != skip)
            .map(|i| self.slots[i].loaded.clone())
            .collect();
        set.push(l.clone());
        let (errors, _) = crate::manifest::validate_set(&set);
        if !errors.is_empty() {
            let list: Vec<String> = errors.iter().map(ToString::to_string).collect();
            return Err(list.join("; "));
        }
        for t in l.manifest.publish.iter().chain(&l.manifest.subscribe) {
            match self.bus.get(&t.topic) {
                Some(have)
                    if have.record_size == t.record_size
                        && l.manifest.publish.iter().any(|p| p.topic == t.topic)
                        && p_lossless(l, &t.topic) != have.lossless =>
                {
                    return Err(format!(
                        "topic {} is {} here, not in the new version; restart serveslotd to apply",
                        t.topic,
                        if have.lossless { "lossless" } else { "lossy" }
                    ))
                }
                Some(have)
                    if have.record_size == t.record_size
                        && (t.capacity.is_none() || t.capacity == Some(have.capacity)) => {}
                Some(have) if have.record_size == t.record_size => {
                    return Err(format!(
                        "topic {} has capacity {} here, {:?} in the new version; restart serveslotd to apply",
                        t.topic, have.capacity, t.capacity
                    ))
                }
                Some(have) => {
                    return Err(format!(
                        "topic {} has record_size {} here, {} in the new version; restart serveslotd to apply",
                        t.topic, have.record_size, t.record_size
                    ))
                }
                None => {
                    return Err(format!(
                        "topic {} is new; restart serveslotd to apply",
                        t.topic
                    ))
                }
            }
        }
        Ok(())
    }

    /// Stops plugin `name` and starts `l` (its new version) in its place;
    /// other plugins are not touched. Refused, with the old version left
    /// running, if `l` is not [compatible](Self::compatible).
    pub fn replace(&mut self, l: Loaded) -> Result<(), String> {
        let i = self
            .slots
            .iter()
            .position(|s| s.loaded.manifest.name == l.manifest.name)
            .ok_or(format!("no plugin {}", l.manifest.name))?;
        self.compatible(&l, Some(i))?;
        let prepared = limits::prepare(&self.mode, &l.manifest.name, &l.manifest.limits)
            .map_err(|e| format!("{}: limits: {e}", l.manifest.name))?;
        self.stop(i);
        let s = &mut self.slots[i];
        s.loaded = l;
        s.prepared = prepared;
        s.failures = 0;
        s.last_exit = None;
        s.trial = None;
        self.spawn(i);
        Ok(())
    }

    /// Adds and starts a plugin that is not running yet.
    pub fn add(&mut self, l: Loaded) -> Result<(), String> {
        self.compatible(&l, None)?;
        let slot = self.new_slot(l).map_err(|e| e.to_string())?;
        self.slots.push(slot);
        self.spawn(self.slots.len() - 1);
        Ok(())
    }

    /// Stops one plugin: SIGTERM to its group, SIGKILL after the grace
    /// period; leftovers are reaped by [`tick`](Self::tick).
    fn stop(&mut self, i: usize) {
        let grace = self.cfg.stop_grace;
        let s = &mut self.slots[i];
        s.restart_at = None;
        if let Some(pid) = s.pid.take() {
            let _ = rustix::process::kill_process_group(pid, Signal::TERM);
            let deadline = Instant::now() + grace;
            while Instant::now() < deadline {
                if let Some(exit) = reap_group(pid, Some(pid)).flatten() {
                    let exit = classify(s, exit);
                    s.last_exit = Some(exit);
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let _ = rustix::process::kill_process_group(pid, Signal::KILL);
            s.dead_groups.push(pid);
        }
        s.state = State::Stopped;
    }

    /// Follows installed slots (crate::install) under `dir`: a slot whose
    /// `current` now names another version is restarted on it, on
    /// probation (see [`check_trials`](Self::check_trials)); a new slot is
    /// started. A version that cannot be applied is reported once and the
    /// running one is kept, with `current` pointed back at it. Returns what
    /// happened, for the log.
    pub fn sync_installed(&mut self, dir: &Path) -> Vec<String> {
        let mut out = self.check_trials();
        let Ok(entries) = fs::read_dir(dir) else {
            return out;
        };
        for e in entries.flatten() {
            let Ok(slot_dir) = fs::canonicalize(e.path()) else {
                continue;
            };
            let Some(cur) = crate::install::current_dir(&slot_dir) else {
                continue;
            };
            let Ok(file) = fs::canonicalize(cur.join(crate::manifest::MANIFEST_FILE)) else {
                continue;
            };
            if self.slots.iter().any(|s| s.loaded.file == file) || self.rejected.contains(&file) {
                continue;
            }
            // The plugin now running from this slot, if any.
            let running = self
                .slots
                .iter()
                .position(|s| s.loaded.file.parent().and_then(Path::parent) == Some(&slot_dir));
            let res = crate::manifest::load(&file)
                .map_err(|d| {
                    d.iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .and_then(|l| {
                    let version = l.manifest.version.clone();
                    match running {
                        Some(i) if self.slots[i].loaded.manifest.name == l.manifest.name => {
                            let before = self.slots[i].loaded.clone();
                            self.replace(l)?;
                            let s = &mut self.slots[i];
                            s.trial = Some(Trial {
                                since: Instant::now(),
                                restarts_before: s.restarts,
                                old: before.clone(),
                            });
                            Ok(format!(
                                "{}: {} -> {version} (on probation)",
                                before.manifest.name, before.manifest.version
                            ))
                        }
                        Some(_) => Err("the plugin name changed".to_string()),
                        None => self
                            .add(l)
                            .map(|()| format!("{}: started {version}", slot_dir.display())),
                    }
                });
            match res {
                Ok(msg) => out.push(msg),
                Err(err) => {
                    out.push(format!("{}: not applied: {err}", file.display()));
                    if let Some(i) = running {
                        let keep = self.slots[i].loaded.clone();
                        out.push(back_to(&slot_dir, &keep, &file, "not_applied", &err));
                    }
                    self.rejected.push(file);
                }
            }
        }
        out
    }

    /// Ends probations: a new version that crashed, or did not say Hello
    /// within `health.ready_seconds`, is replaced by the version it
    /// replaced (also on disk); one that ran `health.stable_seconds` is kept.
    pub fn check_trials(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        for i in 0..self.slots.len() {
            let s = &self.slots[i];
            let Some(t) = &s.trial else { continue };
            let h = &s.loaded.manifest.health;
            let age = t.since.elapsed();
            let ready = s.ready.load(Ordering::Relaxed);
            let crashed = s.restarts > t.restarts_before
                || matches!(s.state, State::Backoff | State::Failed(_))
                || s.last_exit.is_some_and(Exit::is_failure);
            let late =
                h.ready_seconds > 0 && !ready && age >= Duration::from_secs(h.ready_seconds.into());
            let file = s.loaded.file.clone();
            let slot_dir = file.parent().and_then(Path::parent).map(Path::to_path_buf);
            if crashed || late {
                let why = if crashed {
                    format!("crashed ({:?})", s.last_exit)
                } else {
                    format!("no Hello within {} s", h.ready_seconds)
                };
                let old = self.slots[i].trial.take().expect("on trial").old;
                let version = self.slots[i].loaded.manifest.version.clone();
                if let Some(d) = &slot_dir {
                    out.push(back_to(d, &old, &file, "rolled_back", &why));
                }
                match self.replace(old) {
                    Ok(()) => out.push(format!(
                        "{}: {version} {why}; rolled back to {}",
                        self.slots[i].loaded.manifest.name, self.slots[i].loaded.manifest.version
                    )),
                    Err(e) => out.push(format!("rollback failed: {e}")),
                }
                // A rolled-back version is not tried again until reinstalled.
                self.rejected.push(file);
            } else if age >= Duration::from_secs(h.stable_seconds.into())
                && (h.ready_seconds == 0 || ready)
            {
                let s = &mut self.slots[i];
                s.trial = None;
                if let Some(d) = &slot_dir {
                    let v = &s.loaded.manifest.version;
                    let _ = crate::install::write_status(d, "ok", v, v, "healthy");
                }
                out.push(format!(
                    "{}: {} healthy, kept",
                    s.loaded.manifest.name, s.loaded.manifest.version
                ));
            }
        }
        out
    }

    pub fn limit_mode(&self) -> &Mode {
        &self.mode
    }

    /// The topic registry (e.g. to watch a topic from the runtime side).
    pub fn bus(&self) -> &Bus {
        &self.bus
    }

    pub fn isolation(&self) -> Isolation {
        self.isolation
    }

    /// Starts every plugin.
    pub fn start_all(&mut self) {
        for i in 0..self.slots.len() {
            self.spawn(i);
        }
    }

    /// Plugin log file.
    pub fn log_path(&self, name: &str) -> PathBuf {
        self.cfg.state_dir.join(name).join("plugin.log")
    }

    fn spawn(&mut self, i: usize) {
        let slot = &mut self.slots[i];
        slot.ready = Arc::default();
        let env = SpawnEnv {
            cfg: &self.cfg,
            bus: &self.bus,
            devices: self.devices.as_ref(),
            isolation: self.isolation,
        };
        match spawn_plugin(&env, slot) {
            Ok(pid) => {
                slot.pid = Some(pid);
                slot.started = Instant::now();
                slot.oom_before = limits::oom_kills(&slot.prepared);
                slot.state = State::Running {
                    pid: pid.as_raw_nonzero().get() as u32,
                };
            }
            Err(e) => {
                slot.pid = None;
                slot.state = State::Failed(format!("cannot start: {e}"));
            }
        }
    }

    /// Reaps exited processes and restarts due plugins. Call periodically.
    pub fn tick(&mut self) {
        let now = Instant::now();
        for i in 0..self.slots.len() {
            let slot = &mut self.slots[i];
            slot.dead_groups.retain(|g| reap_group(*g, None).is_some());
            if let Some(pid) = slot.pid {
                if let Some(exit) = reap_group(pid, Some(pid)).flatten() {
                    let exit = classify(slot, exit);
                    self.on_exit(i, exit);
                } else if slot.failures > 0 && now - slot.started >= self.cfg.stable_after {
                    slot.failures = 0;
                }
            }
            let slot = &mut self.slots[i];
            if slot.state == State::Backoff && slot.restart_at.is_some_and(|t| now >= t) {
                slot.restart_at = None;
                slot.restarts += 1;
                self.spawn(i);
            }
        }
    }

    fn on_exit(&mut self, i: usize, exit: Exit) {
        let cfg = &self.cfg;
        let slot = &mut self.slots[i];
        let pid = slot.pid.take().expect("running slot has a pid");
        // The plugin is its process group: clear out anything it left behind.
        let _ = rustix::process::kill_process_group(pid, Signal::KILL);
        slot.dead_groups.push(pid);
        slot.last_exit = Some(exit);
        // A dead subscriber must not stall a lossless publisher; the next
        // run joins again at the newest record.
        self.bus.release_cursors(&slot.loaded.manifest.name);
        if !exit.is_failure() {
            slot.state = State::Done;
            return;
        }
        slot.failures += 1;
        if slot.failures >= cfg.max_failures {
            slot.state = State::Failed(format!(
                "{} consecutive failures, last: {exit:?}",
                slot.failures
            ));
            return;
        }
        let shift = (slot.failures - 1).min(16);
        let delay = (cfg.backoff_initial * (1u32 << shift)).min(cfg.backoff_max);
        slot.restart_at = Some(Instant::now() + delay);
        slot.state = State::Backoff;
    }

    pub fn status(&self) -> Vec<Status> {
        self.slots
            .iter()
            .map(|s| Status {
                name: s.loaded.manifest.name.clone(),
                state: s.state.clone(),
                restarts: s.restarts,
                last_exit: s.last_exit,
            })
            .collect()
    }

    /// SIGTERM to every plugin group, SIGKILL after the grace period, then
    /// reaps everything. Leaves no plugin process behind.
    pub fn shutdown(&mut self) {
        for s in &mut self.slots {
            s.restart_at = None;
            if let Some(pid) = s.pid {
                let _ = rustix::process::kill_process_group(pid, Signal::TERM);
            }
        }
        let deadline = Instant::now() + self.cfg.stop_grace;
        while Instant::now() < deadline && self.slots.iter().any(|s| s.pid.is_some()) {
            for s in &mut self.slots {
                if let Some(pid) = s.pid {
                    if let Some(exit) = reap_group(pid, Some(pid)).flatten() {
                        s.last_exit = Some(classify(s, exit));
                        s.dead_groups.push(pid);
                        s.pid = None;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        for s in &mut self.slots {
            if let Some(pid) = s.pid.take() {
                s.dead_groups.push(pid);
            }
            s.state = State::Stopped;
            for g in std::mem::take(&mut s.dead_groups) {
                let _ = rustix::process::kill_process_group(g, Signal::KILL);
                while reap_group_blocking(g) {}
            }
        }
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        if self
            .slots
            .iter()
            .any(|s| s.pid.is_some() || !s.dead_groups.is_empty())
        {
            self.cfg.stop_grace = Duration::ZERO;
            self.shutdown();
        }
    }
}

fn classify(slot: &Slot, exit: Exit) -> Exit {
    if limits::oom_kills(&slot.prepared) > slot.oom_before {
        Exit::OutOfMemory
    } else {
        exit
    }
}

/// Reaps whatever has exited in group `pgid` without blocking.
/// Returns `None` when the group has no children left, otherwise
/// `Some(exit of main)` (inner `None` if `main` has not exited).
/// Whether `l` publishes `topic` lossless.
fn p_lossless(l: &Loaded, topic: &str) -> bool {
    l.manifest
        .publish
        .iter()
        .any(|p| p.topic == topic && p.lossless)
}

fn reap_group(pgid: Pid, main: Option<Pid>) -> Option<Option<Exit>> {
    let mut main_exit = None;
    loop {
        match rustix::process::waitpgid(pgid, WaitOptions::NOHANG) {
            Ok(Some((pid, st))) => {
                if Some(pid) == main {
                    main_exit = Some(match st.terminating_signal() {
                        Some(sig) => Exit::Signal(sig),
                        None => Exit::Code(st.exit_status().unwrap_or(-1)),
                    });
                }
            }
            Ok(None) => return Some(main_exit),
            Err(rustix::io::Errno::INTR) => {}
            // ECHILD: nothing of ours is left in this group.
            Err(_) => return main_exit.map(Some),
        }
    }
}

/// Blocks until one member of `pgid` is reaped; false when none are left.
fn reap_group_blocking(pgid: Pid) -> bool {
    loop {
        match rustix::process::waitpgid(pgid, WaitOptions::empty()) {
            Ok(_) => return true,
            Err(rustix::io::Errno::INTR) => {}
            Err(_) => return false,
        }
    }
}

/// oom_score_adj of plugins: under system-wide memory pressure the kernel
/// kills a plugin (which is restarted) before the runtime or other programs.
pub const PLUGIN_OOM_SCORE_ADJ: &[u8] = b"500";
/// oom_score_adj the runtime asks for itself; lowering needs
/// CAP_SYS_RESOURCE, so without it the runtime keeps its inherited value.
const RUNTIME_OOM_SCORE_ADJ: &str = "-500";

fn protect_from_oom_killer() {
    let _ = fs::write("/proc/self/oom_score_adj", RUNTIME_OOM_SCORE_ADJ);
}

const PLUGIN_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

/// Sets close-on-exec on every fd of this process above stderr. Fds the
/// runtime itself inherited without the flag (e.g. a parent's jobserver
/// pipe) would otherwise leak into every plugin. Our own fds already have it.
fn mark_inherited_cloexec() {
    let Ok(dir) = fs::read_dir("/proc/self/fd") else {
        return;
    };
    let fds: Vec<i32> = dir
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .filter(|fd| *fd > 2)
        .collect();
    for fd in fds {
        set_cloexec(fd);
    }
}

#[allow(unsafe_code)]
fn set_cloexec(fd: i32) {
    // SAFETY: only borrowed for one fcntl; if the fd was closed in the
    // meantime the call fails with EBADF and nothing happens.
    let fd = unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) };
    if let Ok(flags) = rustix::io::fcntl_getfd(fd) {
        let _ = rustix::io::fcntl_setfd(fd, flags | rustix::io::FdFlags::CLOEXEC);
    }
}

const NOBODY: u32 = 65534;

fn run_as_gid(r: RunAs) -> u32 {
    match r {
        RunAs::User { gid, .. } => gid,
        _ => NOBODY,
    }
}

struct SpawnEnv<'a> {
    cfg: &'a Config,
    bus: &'a Arc<Bus>,
    devices: &'a dyn DeviceProvider,
    isolation: Isolation,
}

fn spawn_plugin(env: &SpawnEnv<'_>, slot: &Slot) -> io::Result<Pid> {
    let (cfg, bus) = (env.cfg, env.bus);
    let m = &slot.loaded.manifest;
    // Devices first: if one is missing the plugin does not start.
    let opened = devices::open_all(env.devices, &m.needs)?;
    mark_inherited_cloexec();
    let dir = cfg.state_dir.join(&m.name);
    let work = dir.join("work");
    let log = RotatingLog::open(&dir.join("plugin.log"), cfg.log_max_bytes)?;
    let (rd, wr) = rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)?;
    let wr2 = wr.try_clone()?;
    // Control socket. Both ends stay close-on-exec in the runtime; only the
    // forked child clears the flag on its end (see `ChildSetup::run`), so a
    // concurrent spawn elsewhere can never inherit it.
    let sandbox = sandbox_for(env, slot, &work)?;
    let (rt_end, plugin_end) = serveslot_proto::wire::pair()?;
    let control_fd = std::os::fd::AsRawFd::as_raw_fd(&plugin_end).to_string();

    // Absolute: the child changes into its work dir before exec, where a
    // manifest-relative path would no longer resolve.
    let exec = std::path::absolute(slot.loaded.exec_path())?;
    let args = expand_args(&m.args, slot.loaded.dir(), &exec)?;
    let mut cmd = Command::new(exec);
    cmd.args(&args)
        .env_clear()
        .envs(&m.env)
        .env("PATH", PLUGIN_PATH)
        .env("HOME", &work)
        .env("TMPDIR", &work)
        .env(serveslot_proto::PLUGIN_NAME_ENV, &m.name)
        .env(serveslot_proto::CONTROL_FD_ENV, control_fd)
        .current_dir(&work)
        .stdin(Stdio::null())
        .stdout(Stdio::from(wr))
        .stderr(Stdio::from(wr2));
    let child_setup = ChildSetup {
        parent: rustix::process::getpid(),
        cgroup_procs: slot.prepared.cgroup_procs.clone(),
        data_limit: slot.prepared.data_limit,
        control: plugin_end,
        hide_dev: env.isolation.dev_hidden,
        ids: env.isolation.uid.map(|uid| (uid, run_as_gid(cfg.run_as))),
        new_netns: env.isolation.netns && m.needs.net == Net::None,
        sandbox,
    };
    child_setup.install(&mut cmd);
    let child = cmd.spawn()?;
    // `cmd` holds the pipe's write ends and the plugin's control end; drop
    // it so the logger sees EOF and the socket closes when the plugin dies.
    drop(cmd);
    let pid = Pid::from_child(&child);
    drop(child); // We reap by pid ourselves.
    let mut grants = Grants::from_manifest(m);
    grants.ready = Arc::clone(&slot.ready);
    let bus = Arc::clone(bus);
    std::thread::Builder::new()
        .name(format!("ctl-{}", m.name))
        .stack_size(64 * 1024)
        .spawn(move || {
            let name = grants.name.clone();
            if let Err(e) = control::serve(rt_end, grants, bus, opened) {
                eprintln!("serveslotd: {name}: control channel: {e}");
            }
        })?;
    let (name, sink) = (m.name.clone(), cfg.line_sink.clone());
    std::thread::Builder::new()
        .name(format!("log-{}", m.name))
        .stack_size(64 * 1024)
        .spawn(move || {
            log.pump(
                fs::File::from(rd),
                sink.as_ref().map(|s| (name.as_str(), s.clone())),
            )
        })?;
    Ok(pid)
}

/// Everything the forked child does before `exec`.
struct ChildSetup {
    parent: Pid,
    cgroup_procs: Option<CString>,
    data_limit: Option<u64>,
    /// Plugin end of the control socket, kept open across exec.
    control: std::os::fd::OwnedFd,
    hide_dev: bool,
    /// (uid, gid) to switch to.
    ids: Option<(u32, u32)>,
    new_netns: bool,
    sandbox: crate::sandbox::Prepared,
}

impl ChildSetup {
    #[allow(unsafe_code)]
    fn install(self, cmd: &mut Command) {
        // SAFETY: the closure runs between fork and exec, where only
        // async-signal-safe operations are allowed. It performs raw syscalls
        // only (setsid, unshare, mount, open_tree, move_mount, mkdir, symlink,
        // prctl, getppid, fcntl, open, write, close, setrlimit, set*id) on
        // data prepared before the fork (C string literals, integers); it
        // does not allocate or take locks.
        unsafe {
            cmd.pre_exec(move || self.run());
        }
    }

    fn run(&self) -> io::Result<()> {
        use rustix::process::{Resource, Rlimit};
        rustix::process::setsid()?;
        // Raising the score needs no privilege; ignore a missing /proc.
        if let Ok(fd) = rustix::fs::open(
            c"/proc/self/oom_score_adj",
            rustix::fs::OFlags::WRONLY | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        ) {
            let _ = rustix::io::write(&fd, PLUGIN_OOM_SCORE_ADJ);
        }
        if let Some(procs) = &self.cgroup_procs {
            let fd = rustix::fs::open(
                procs.as_c_str(),
                rustix::fs::OFlags::WRONLY | rustix::fs::OFlags::CLOEXEC,
                rustix::fs::Mode::empty(),
            )?;
            rustix::io::write(&fd, b"0")?;
        }
        if let Some(bytes) = self.data_limit {
            rustix::process::setrlimit(
                Resource::Data,
                Rlimit {
                    current: Some(bytes),
                    maximum: Some(bytes),
                },
            )?;
        }
        if self.hide_dev {
            private_dev()?;
        }
        if self.new_netns {
            // SAFETY: single-threaded child, as for the mount namespace.
            #[allow(unsafe_code)]
            unsafe {
                rustix::thread::unshare_unsafe(rustix::thread::UnshareFlags::NEWNET)?
            };
        }
        rustix::io::fcntl_setfd(&self.control, rustix::io::FdFlags::empty())?;
        if let Some((uid, gid)) = self.ids {
            // In the forked child there is a single thread, so the
            // thread-level calls change the whole process.
            rustix::thread::set_thread_groups(&[])?;
            rustix::thread::set_thread_gid(rustix::process::Gid::from_raw(gid))?;
            rustix::thread::set_thread_uid(rustix::process::Uid::from_raw(uid))?;
        }
        // After the uid change: changing credentials clears PDEATHSIG.
        rustix::process::set_parent_process_death_signal(Some(Signal::KILL))?;
        // The runtime may have died before PDEATHSIG was armed.
        if rustix::process::getppid() != Some(self.parent) {
            return Err(io::Error::other("runtime exited"));
        }
        // Last: the seccomp filter forbids several of the calls above.
        self.sandbox.apply()
    }
}

/// Device nodes every program may expect; everything else in /dev is gone.
const KEEP_DEV: [&std::ffi::CStr; 5] = [
    c"/dev/null",
    c"/dev/zero",
    c"/dev/full",
    c"/dev/random",
    c"/dev/urandom",
];

/// Runs in the forked child: new mount namespace with a tmpfs over /dev
/// holding only [`KEEP_DEV`], /dev/shm and the /dev/fd links.
#[allow(unsafe_code)]
fn private_dev() -> io::Result<()> {
    use rustix::fs::{Mode, OFlags, CWD};
    use rustix::mount::*;
    // SAFETY: the child is single-threaded, so unsharing the mount namespace
    // cannot surprise another thread.
    unsafe { rustix::thread::unshare_unsafe(rustix::thread::UnshareFlags::NEWNS)? };
    mount_change(
        c"/",
        MountPropagationFlags::REC | MountPropagationFlags::PRIVATE,
    )?;
    let mut keep: [Option<std::os::fd::OwnedFd>; 5] = [None, None, None, None, None];
    for (slot, path) in keep.iter_mut().zip(KEEP_DEV) {
        *slot = open_tree(
            CWD,
            path,
            OpenTreeFlags::OPEN_TREE_CLONE | OpenTreeFlags::OPEN_TREE_CLOEXEC,
        )
        .ok();
    }
    mount(
        c"tmpfs",
        c"/dev",
        c"tmpfs",
        MountFlags::NOSUID | MountFlags::NOEXEC,
        c"mode=755,size=64k",
    )?;
    for (tree, path) in keep.iter().zip(KEEP_DEV) {
        if let Some(tree) = tree {
            drop(rustix::fs::open(
                path,
                OFlags::CREATE | OFlags::WRONLY | OFlags::CLOEXEC,
                Mode::from_raw_mode(0o666),
            )?);
            move_mount(
                tree,
                c"",
                CWD,
                path,
                MoveMountFlags::MOVE_MOUNT_F_EMPTY_PATH,
            )?;
        }
    }
    rustix::fs::mkdir(c"/dev/shm", Mode::from_raw_mode(0o1777))?;
    mount(
        c"tmpfs",
        c"/dev/shm",
        c"tmpfs",
        MountFlags::NOSUID | MountFlags::NODEV,
        c"mode=1777,size=16m",
    )?;
    for (target, link) in [
        (c"/proc/self/fd", c"/dev/fd"),
        (c"/proc/self/fd/0", c"/dev/stdin"),
        (c"/proc/self/fd/1", c"/dev/stdout"),
        (c"/proc/self/fd/2", c"/dev/stderr"),
    ] {
        rustix::fs::symlink(target, link)?;
    }
    Ok(())
}

/// `${SLOT_DIR}` in an argument is the plugin's folder (absolute), `${ARCH}`
/// the architecture of its executable (`bin/<arch>` in a package): files a
/// package ships, such as a config or bundled libraries, can be named in
/// `args` although the plugin starts in its work folder (D-075).
fn expand_args(
    args: &[String],
    dir: &std::path::Path,
    exec: &std::path::Path,
) -> std::io::Result<Vec<String>> {
    if !args.iter().any(|a| a.contains("${")) {
        return Ok(args.to_vec());
    }
    let slot_dir = std::path::absolute(dir)?.to_string_lossy().into_owned();
    let mut head = [0u8; 64];
    let n = std::io::Read::read(&mut std::fs::File::open(exec)?, &mut head)?;
    let arch = crate::package::detect_arch(&head[..n]).unwrap_or("any");
    Ok(args
        .iter()
        .map(|a| a.replace("${SLOT_DIR}", &slot_dir).replace("${ARCH}", arch))
        .collect())
}

/// Landlock rules and seccomp program for one plugin; refuses a `strict`
/// plugin when the kernel cannot enforce them.
fn sandbox_for(
    env: &SpawnEnv<'_>,
    slot: &Slot,
    work: &Path,
) -> io::Result<crate::sandbox::Prepared> {
    use crate::sandbox::{Prepared, Rules, DEV_RW, SYSTEM_READ};
    if !env.cfg.sandbox {
        return Ok(Prepared::default());
    }
    let m = &slot.loaded.manifest;
    let support = env.isolation.sandbox;
    if let Some(missing) = support.missing().filter(|_| m.strict) {
        return Err(io::Error::other(format!("strict: kernel lacks {missing}")));
    }
    let exec = std::path::absolute(slot.loaded.exec_path())?;
    let mut read: Vec<PathBuf> = SYSTEM_READ.iter().map(PathBuf::from).collect();
    read.push(std::path::absolute(slot.loaded.dir())?);
    read.push(exec);
    read.extend(m.needs.read.iter().map(PathBuf::from));
    let mut write: Vec<PathBuf> = DEV_RW.iter().map(PathBuf::from).collect();
    write.push(work.to_path_buf());
    write.extend(m.needs.write.iter().map(PathBuf::from));
    let rules = Rules {
        list: vec!["/dev".into()],
        read,
        write,
        net: m.needs.net != Net::None,
    };
    Prepared::build(support, &rules)
}

/// What this kernel and process can enforce, as JSON (`serveslotd features`).
pub fn features_json() -> String {
    let s = crate::sandbox::probe();
    let (mode, why) = limits::detect(true);
    let cgroup = matches!(mode, Mode::Cgroup { .. });
    let release = rustix::system::uname()
        .release()
        .to_string_lossy()
        .into_owned();
    format!(
        "{{\"kernel\": {release:?}, \"arch\": {:?}, \"root\": {}, \"landlock_abi\": {}, \"seccomp\": {}, \"mount_namespace\": {}, \"net_namespace\": {}, \"cgroup_v2_memory\": {cgroup}, \"cgroup_note\": {:?}}}",
        std::env::consts::ARCH,
        rustix::process::getuid().is_root(),
        s.landlock_abi,
        s.seccomp,
        probe_mount_namespace(),
        probe_net_namespace(),
        why.unwrap_or_default(),
    )
}

/// Can this process give children an empty network namespace?
#[allow(unsafe_code)]
fn probe_net_namespace() -> bool {
    const SUPPORTED: i32 = 125;
    let mut cmd = Command::new("/");
    // SAFETY: same constraints as `ChildSetup::install`; one raw syscall.
    unsafe {
        cmd.pre_exec(|| {
            rustix::thread::unshare_unsafe(rustix::thread::UnshareFlags::NEWNET)?;
            Err(io::Error::from_raw_os_error(SUPPORTED))
        });
    }
    matches!(cmd.spawn(), Err(e) if e.raw_os_error() == Some(SUPPORTED))
}

/// Can this process give children a private /dev? Forks a child that tries
/// and reports back without exec'ing anything.
#[allow(unsafe_code)]
fn probe_mount_namespace() -> bool {
    const SUPPORTED: i32 = 125; // ECANCELED: "worked, stop before exec"
    let mut cmd = Command::new("/");
    // SAFETY: same constraints as `ChildSetup::install`; only raw syscalls.
    unsafe {
        cmd.pre_exec(|| {
            private_dev()?;
            Err(io::Error::from_raw_os_error(SUPPORTED))
        });
    }
    matches!(cmd.spawn(), Err(e) if e.raw_os_error() == Some(SUPPORTED))
}
