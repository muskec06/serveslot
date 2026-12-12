//! Process supervisor: starts plugins, watches them and restarts only the
//! one that crashed.
//!
//! Every plugin runs in its own session (process group). The runtime treats
//! the group as the plugin: when the plugin's main process exits, whatever is
//! left in its group is killed, so no orphans survive. Plugins also get
//! `PR_SET_PDEATHSIG=SIGKILL`, so they die if the runtime is killed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serveslot_proto::os::AsRawFd;

use crate::bus::Bus;
use crate::control::{self, Grants};
use crate::devices::{self, DeviceProvider, KernelDevices};
use crate::limits::{self, Mode, Prepared};
use crate::logfile::{LineSink, RotatingLog};
use crate::manifest::{Loaded, Net};
use crate::platform::child::{
    become_subreaper, cloexec_pipe, forget_plugin, mark_inherited_cloexec, probe_mount_namespace,
    probe_net_namespace, protect_from_oom_killer, record_plugin, stop_leftover,
};
use crate::platform::Group;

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
    /// Set up the cgroup subtree even when no plugin asks for memory or cpu
    /// limits, so the process limit (D-062) and plugins installed later are
    /// covered. It moves this process into a leaf group: right for a
    /// service (serveslotd), not for an application that embeds the host.
    pub cgroup_always: bool,
    /// Give each plugin a private, nearly empty `/dev` (mount namespace).
    pub hide_dev: bool,
    /// User the plugins run as.
    pub run_as: RunAs,
    /// File, network and system-call restrictions (see [`crate::sandbox`]).
    pub sandbox: bool,
    /// Optional hook that also receives every plugin output line (the file
    /// log stays); serveslotd forwards them to journald.
    pub line_sink: Option<LineSink>,
    /// The embedding application's part in flow control (lossless topics
    /// it publishes, its cursor slot); empty for serveslotd.
    pub app: crate::bus::AppFlow,
    /// A lossless subscriber whose cursor holds back a full ring this long
    /// without moving is restarted (it counts as a failure), so a frozen
    /// or hostile reader cannot stall a topic for good (D-085). Keep it
    /// above a subscriber's longest sleep (4 s): a missed wake-up delays a
    /// reader that long. `None`: never.
    pub lossless_stall: Option<Duration>,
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
    /// Plugins start in their own user namespace (non-root runtime), which
    /// gives them the private /dev and network namespace without root.
    pub user_ns: bool,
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
            cgroup_always: false,
            hide_dev: true,
            run_as: RunAs::Auto,
            sandbox: true,
            line_sink: None,
            app: crate::bus::AppFlow::default(),
            lossless_stall: Some(Duration::from_secs(10)),
        }
    }
}

/// How a plugin process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Code(i32),
    Signal(i32),
    /// Killed for exceeding its memory limit (Linux: the kernel, cgroup;
    /// macOS: the runtime's footprint check).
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
    /// The running instance (its process group / Job object).
    pid: Option<Group>,
    started: Instant,
    restart_at: Option<Instant>,
    failures: u32,
    restarts: u32,
    last_exit: Option<Exit>,
    oom_before: u64,
    /// Groups of exited instances whose leftovers are still being reaped.
    dead_groups: Vec<Group>,
    /// Set by the control thread once the current instance said Hello.
    ready: Arc<AtomicBool>,
    /// A newly installed version on probation (faz-2/04).
    trial: Option<Trial>,
    /// Restarts by the lossless stall guard (faz-8/06b K2). Unlike
    /// `failures`, a stable run does not reset it: a reader that holds its
    /// cursor back on purpose runs "stable" between kills.
    stall_kills: u32,
    /// The running instance was killed by the stall guard.
    stall_killed: bool,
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
    /// Lossless readers holding back a full ring: (topic, plugin) →
    /// (cursor, since when).
    stalls: std::collections::HashMap<(String, String), (u64, Instant)>,
    next_stall_check: Instant,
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
        // Without root, an unprivileged user namespace stands in for the
        // privileges the mount and network namespaces need.
        let user_ns = cfg.sandbox
            && !is_root()
            && !matches!(cfg.run_as, RunAs::User { .. })
            && crate::platform::child::UserNs::probe().is_some();
        let isolation = Isolation {
            dev_hidden: cfg.hide_dev
                && {
                    let ok = user_ns || probe_mount_namespace();
                    if !ok && cfg!(target_os = "linux") {
                        warnings.push(
                        "cannot create mount namespaces (needs root or unprivileged user namespaces); plugins can see /dev"
                            .to_string(),
                    );
                    }
                    ok
                },
            uid: match cfg.run_as {
                RunAs::Same => None,
                RunAs::User { uid, .. } => Some(uid),
                RunAs::Auto => is_root().then_some(NOBODY),
            },
            sandbox: if cfg.sandbox {
                crate::sandbox::probe()
            } else {
                crate::sandbox::Support::default()
            },
            netns: cfg.sandbox && (user_ns || probe_net_namespace()),
            user_ns,
        };
        if cfg.sandbox {
            warnings.extend(isolation.sandbox.warnings());
        }
        // Orphans of plugins are re-parented to us, so we can reap them.
        if let Err(e) = become_subreaper() {
            warnings.push(format!("cannot become child subreaper: {e}"));
        }
        let wants_limits = plugins.iter().any(|l| {
            l.manifest.limits.memory_mb.is_some() || l.manifest.limits.cpu_percent.is_some()
        });
        // The fallback is worth a warning only when a plugin asks for limits.
        let (mode, why) = if wants_limits || cfg.cgroup_always {
            limits::detect(cfg.cgroup)
        } else {
            (Mode::Rlimit, None)
        };
        if let Some(why) = why.filter(|_| wants_limits) {
            warnings.push(format!(
                "cgroup v2 unavailable ({why}); {}",
                limits::FALLBACK_NOTE
            ));
        }
        let bus = Arc::new(Bus::with_app(&plugins, cfg.app.clone())?);
        let mut sup = Self {
            cfg,
            mode,
            bus,
            devices,
            isolation,
            slots: Vec::new(),
            rejected: Vec::new(),
            stalls: Default::default(),
            next_stall_check: Instant::now(),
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
        // A plugin a killed runtime left behind (macOS has no PDEATHSIG).
        if let Some(pid) = stop_leftover(&self.cfg.state_dir.join(&name)) {
            eprintln!(
                "serveslotd: {name}: stopped plugin process {pid} left by a previous runtime"
            );
        }
        #[cfg(unix)]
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
            stall_kills: 0,
            stall_killed: false,
        })
    }

    /// Whether `l` can join the running set in place of slot `skip`:
    /// cross-manifest checks, and topics that exist must keep their record
    /// size, capacity and flow (shared rings cannot change under readers);
    /// new topics are allowed.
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
                // A new topic: no running plugin uses it, so its ring is
                // created when `l` starts (`Bus::add_missing`).
                None => {}
            }
        }
        Ok(())
    }

    /// Creates the rings of `l`'s topics that do not exist yet.
    fn add_topics(&mut self, l: &Loaded) -> Result<(), String> {
        Arc::make_mut(&mut self.bus)
            .add_missing(l)
            .map_err(|e| format!("{}: bus: {e}", l.manifest.name))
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
        self.add_topics(&l)?;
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
        self.add_topics(&l)?;
        let slot = self.new_slot(l).map_err(|e| e.to_string())?;
        self.slots.push(slot);
        self.spawn(self.slots.len() - 1);
        Ok(())
    }

    /// Stops plugin `name` and forgets it: it is no longer supervised and
    /// its sandbox leaves nothing behind (Windows: the AppContainer profile
    /// and the ACL entries on its paths, faz-3/07d). Its state folder
    /// (log, work folder) stays.
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        let i = self
            .slots
            .iter()
            .position(|s| s.loaded.manifest.name == name)
            .ok_or(format!("no plugin {name}"))?;
        self.stop(i);
        let mut slot = self.slots.remove(i);
        // Its processes are gone before the caller deletes its files.
        let end = Instant::now() + Duration::from_secs(2);
        while !slot.dead_groups.is_empty() && Instant::now() < end {
            slot.dead_groups.retain(|g| g.reap(false).is_some());
            std::thread::sleep(Duration::from_millis(10));
        }
        if self.cfg.sandbox && self.isolation.sandbox.missing().is_none() {
            let work = self.cfg.state_dir.join(name).join("work");
            sandbox_rules(&slot.loaded, &work)
                .and_then(|r| crate::sandbox::forget(&r))
                .map_err(|e| format!("{name}: sandbox cleanup: {e}"))?;
        }
        Ok(())
    }

    /// Stops one plugin: SIGTERM to its group, SIGKILL after the grace
    /// period; leftovers are reaped by [`tick`](Self::tick).
    fn stop(&mut self, i: usize) {
        let grace = self.cfg.stop_grace;
        let s = &mut self.slots[i];
        s.restart_at = None;
        if let Some(pid) = s.pid.take() {
            pid.terminate();
            let deadline = Instant::now() + grace;
            while Instant::now() < deadline {
                if let Some(exit) = pid.reap(true).flatten() {
                    let exit = classify(s, exit);
                    s.last_exit = Some(exit);
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            pid.kill();
            s.dead_groups.push(pid);
            forget_plugin(&self.cfg.state_dir.join(&s.loaded.manifest.name));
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
        // A slot folder deleted or marked by `serveslotd uninstall`: its
        // plugin is removed, then the marked folder deleted.
        if let Ok(root) = fs::canonicalize(dir) {
            let gone: Vec<String> = self
                .slots
                .iter()
                .filter(|s| {
                    let slot_dir = s.loaded.file.parent().and_then(Path::parent);
                    slot_dir.is_some_and(|d| {
                        d.parent() == Some(&root) && (!d.exists() || crate::install::is_removed(d))
                    })
                })
                .map(|s| s.loaded.manifest.name.clone())
                .collect();
            for name in gone {
                out.push(match self.remove(&name) {
                    Ok(()) => format!("{name}: removed"),
                    Err(e) => format!("{name}: removed with an error: {e}"),
                });
            }
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return out;
        };
        let entries: Vec<_> = entries.flatten().collect();
        for e in &entries {
            let p = e.path();
            if crate::install::is_removed(&p) && crate::install::delete_removed(&p).is_ok() {
                out.push(format!("{}: slot deleted", p.display()));
            }
        }
        for e in entries {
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
    /// A new version is on probation: [`check_trials`](Self::check_trials)
    /// should run often.
    pub fn on_trial(&self) -> bool {
        self.slots.iter().any(|s| s.trial.is_some())
    }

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
    /// The supervised plugins, as loaded (the running version of each).
    pub fn loaded(&self) -> impl Iterator<Item = &Loaded> {
        self.slots.iter().map(|s| &s.loaded)
    }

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
            Ok(group) => {
                record_plugin(&self.cfg.state_dir.join(&slot.loaded.manifest.name), &group);
                slot.state = State::Running { pid: group.pid() };
                slot.pid = Some(group);
                slot.started = Instant::now();
                slot.stall_killed = false;
                slot.oom_before = limits::oom_kills(&slot.prepared);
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
        if let Some(limit) = self.stall_limit() {
            if now >= self.next_stall_check {
                self.next_stall_check = now + limit / 2;
                self.restart_stalled_readers(now, limit);
            }
        }
        for i in 0..self.slots.len() {
            let slot = &mut self.slots[i];
            slot.dead_groups.retain(|g| g.reap(false).is_some());
            if let Some(group) = slot.pid.clone() {
                if let Some(exit) = group.reap(true).flatten() {
                    let exit = classify(slot, exit);
                    self.on_exit(i, exit);
                } else {
                    limits::enforce(&group, &slot.prepared);
                    if slot.failures > 0 && now - slot.started >= self.cfg.stable_after {
                        slot.failures = 0;
                    }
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

    /// When [`tick`](Self::tick) next has work that no event announces:
    /// a restart after backoff, the end of a failure streak, leftovers of
    /// an exited group still being reaped (soon), or, where memory limits
    /// are polled (macOS, Windows), always soon. `None`: only a child exit
    /// (SIGCHLD) or an outside request makes `tick` useful.
    pub fn next_wakeup(&self, soon: Duration) -> Option<Instant> {
        let now = Instant::now();
        let mut next: Option<Instant> = None;
        let mut at = |t: Instant| next = Some(next.map_or(t, |n| n.min(t)));
        for s in &self.slots {
            if !s.dead_groups.is_empty() {
                at(now + soon);
            }
            if let Some(t) = s.restart_at {
                at(t);
            }
            if s.pid.is_some() && s.failures > 0 {
                at(s.started + self.cfg.stable_after);
            }
        }
        if self.stall_limit().is_some() {
            at(self.next_stall_check);
        }
        next
    }

    /// The stall limit, if any lossless topic has subscribers to watch.
    fn stall_limit(&self) -> Option<Duration> {
        self.cfg
            .lossless_stall
            .filter(|_| self.bus.topics().any(|t| t.has_cursors()))
    }

    /// Kills each lossless subscriber whose cursor has held back a full
    /// ring for `limit`; the exit path frees its cursor and restarts it.
    fn restart_stalled_readers(&mut self, now: Instant, limit: Duration) {
        use std::io::Write as _;
        let mut seen = std::collections::HashSet::new();
        let mut stalled = Vec::new();
        for t in self.bus.topics() {
            let readers = match t.blocking_readers() {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("serveslotd: {}: reading cursors: {e}", t.name);
                    continue;
                }
            };
            for (plugin, cursor) in readers {
                let key = (t.name.clone(), plugin);
                let since = match self.stalls.get(&key) {
                    Some(&(c, since)) if c == cursor => since,
                    _ => now,
                };
                if now - since >= limit {
                    stalled.push(key.clone());
                    continue;
                }
                self.stalls.insert(key.clone(), (cursor, since));
                seen.insert(key);
            }
        }
        self.stalls.retain(|k, _| seen.contains(k));
        for (topic, plugin) in stalled {
            let log = self.log_path(&plugin);
            let Some(slot) = self
                .slots
                .iter_mut()
                .find(|s| s.loaded.manifest.name == plugin)
            else {
                continue;
            };
            let Some(group) = &slot.pid else { continue };
            slot.stall_killed = true;
            let msg = format!(
                "serveslotd: {plugin}: lossless reader of {topic} held back the publisher \
                 for {limit:?}; restarting it"
            );
            eprintln!("{msg}");
            if let Ok(mut f) = fs::OpenOptions::new().append(true).open(&log) {
                let _ = writeln!(f, "{msg}");
            }
            group.kill();
        }
    }

    fn on_exit(&mut self, i: usize, exit: Exit) {
        let cfg = &self.cfg;
        let slot = &mut self.slots[i];
        let pid = slot.pid.take().expect("running slot has a pid");
        forget_plugin(&cfg.state_dir.join(&slot.loaded.manifest.name));
        // The plugin is its process group: clear out anything it left behind,
        // and with a cgroup also what left the group.
        pid.kill();
        limits::kill_all(&slot.prepared);
        slot.dead_groups.push(pid);
        slot.last_exit = Some(exit);
        // A dead subscriber must not stall a lossless publisher; the next
        // run joins again at the newest record.
        self.bus.release_cursors(&slot.loaded.manifest.name);
        if slot.stall_killed {
            slot.stall_kills += 1;
            if slot.stall_kills >= cfg.max_failures {
                slot.state = State::Failed(format!(
                    "held back a lossless publisher {} times",
                    slot.stall_kills
                ));
                return;
            }
        }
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

    /// When the running instance of `name` started (`None` unless running).
    pub fn running_since(&self, name: &str) -> Option<Instant> {
        self.slots
            .iter()
            .find(|s| s.loaded.manifest.name == name)
            .filter(|s| matches!(s.state, State::Running { .. }))
            .map(|s| s.started)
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
            if let Some(pid) = &s.pid {
                pid.terminate();
            }
        }
        let deadline = Instant::now() + self.cfg.stop_grace;
        while Instant::now() < deadline && self.slots.iter().any(|s| s.pid.is_some()) {
            for s in &mut self.slots {
                if let Some(exit) = s.pid.as_ref().and_then(|g| g.reap(true).flatten()) {
                    s.last_exit = Some(classify(s, exit));
                    s.dead_groups.extend(s.pid.take());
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
                g.kill();
                while g.reap_blocking() {}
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

/// Whether `l` publishes `topic` lossless.
fn p_lossless(l: &Loaded, topic: &str) -> bool {
    l.manifest
        .publish
        .iter()
        .any(|p| p.topic == topic && p.lossless)
}

#[cfg(unix)]
const PLUGIN_PATH: &str = "/usr/local/bin:/usr/bin:/bin";

const NOBODY: u32 = 65534;

#[cfg(unix)]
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

fn spawn_plugin(env: &SpawnEnv<'_>, slot: &Slot) -> io::Result<Group> {
    let (cfg, bus) = (env.cfg, env.bus);
    let m = &slot.loaded.manifest;
    // Devices first: if one is missing the plugin does not start.
    let opened = devices::open_all(env.devices, &m.needs)?;
    mark_inherited_cloexec();
    let dir = cfg.state_dir.join(&m.name);
    let work = dir.join("work");
    let log = RotatingLog::open(&dir.join("plugin.log"), cfg.log_max_bytes)?;
    let (rd, wr) = cloexec_pipe()?;
    // Control channel. Both ends stay close-on-exec (non-inheritable) in
    // the runtime; only the new process gets its end (Unix: the forked
    // child clears the flag, see `ChildSetup::run`; Windows: an explicit
    // handle list), so a concurrent spawn elsewhere can never inherit it.
    let sandbox = sandbox_for(env, slot, &work)?;
    let (rt_end, plugin_end) = serveslot_proto::wire::pair()?;
    // Inherited handles keep their value on Windows, as fds do on Unix.
    let control_fd = (plugin_end.as_raw_fd() as usize).to_string();

    // Absolute: the child changes into its work dir before exec, where a
    // manifest-relative path would no longer resolve.
    let exec = std::path::absolute(slot.loaded.exec_path())?;
    let args = expand_args(&m.args, slot.loaded.dir(), &exec)?;
    let mut vars: Vec<(String, std::ffi::OsString)> =
        m.env.iter().map(|(k, v)| (k.clone(), v.into())).collect();
    vars.push((
        serveslot_proto::PLUGIN_NAME_ENV.into(),
        m.name.as_str().into(),
    ));
    vars.push((serveslot_proto::CONTROL_FD_ENV.into(), control_fd.into()));
    let launch = Launch {
        exec: &exec,
        args: &args,
        vars,
        work: &work,
        stdout: wr,
        control: plugin_end,
        sandbox,
    };
    let group = launch_plugin(env, slot, launch)?;
    #[cfg(windows)]
    serveslot_proto::platform::set_peer(
        serveslot_proto::os::AsFd::as_fd(&rt_end),
        group.process(),
    )?;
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
    Ok(group)
}

/// What every platform needs to start a plugin process.
struct Launch<'a> {
    exec: &'a Path,
    args: &'a [String],
    /// The manifest's variables and the runtime's (name, control channel).
    vars: Vec<(String, std::ffi::OsString)>,
    work: &'a Path,
    /// Write end of the log pipe: the plugin's stdout and stderr.
    stdout: serveslot_proto::os::OwnedFd,
    /// The plugin's end of the control channel.
    control: serveslot_proto::os::OwnedFd,
    sandbox: crate::sandbox::Prepared,
}

/// Linux/macOS: fork into a new session; the child is prepared between
/// fork and exec (`ChildSetup`).
#[cfg(unix)]
fn launch_plugin(env: &SpawnEnv<'_>, slot: &Slot, l: Launch<'_>) -> io::Result<Group> {
    use crate::platform::child::ChildSetup;
    let m = &slot.loaded.manifest;
    let wr2 = l.stdout.try_clone()?;
    let mut cmd = l.sandbox.command(l.exec);
    cmd.args(l.args)
        .env_clear()
        .envs(l.vars)
        .env("PATH", PLUGIN_PATH)
        .env("HOME", l.work)
        .env("TMPDIR", l.work)
        .current_dir(l.work)
        .stdin(Stdio::null())
        .stdout(Stdio::from(l.stdout))
        .stderr(Stdio::from(wr2));
    let child_setup = ChildSetup {
        parent: rustix::process::getpid(),
        cgroup_procs: slot.prepared.cgroup_procs.clone(),
        data_limit: slot.prepared.data_limit,
        nproc_limit: slot.prepared.nproc_limit,
        control: l.control,
        hide_dev: env.isolation.dev_hidden,
        ids: env
            .isolation
            .uid
            .map(|uid| (uid, run_as_gid(env.cfg.run_as))),
        new_netns: env.isolation.netns && m.needs.net == Net::None,
        userns: env
            .isolation
            .user_ns
            .then(crate::platform::child::UserNs::current),
        #[cfg(target_os = "linux")]
        hide: if env.isolation.dev_hidden && env.cfg.sandbox && m.needs.net == Net::None {
            crate::platform::child::Hidden::new(hidden_dirs(&slot.loaded, l.work)?)
        } else {
            Default::default()
        },
        sandbox: l.sandbox,
    };
    child_setup.install(&mut cmd);
    let child = cmd.spawn()?;
    // `cmd` holds the pipe's write ends and the plugin's control end; drop
    // it so the logger sees EOF and the socket closes when the plugin dies.
    drop(cmd);
    let group = Group::from_child(&child);
    drop(child); // We reap by group ourselves.
    Ok(group)
}

/// Windows: `CreateProcessW` into a new Job object (the plugin's group),
/// inheriting only the log pipe and the control channel.
#[cfg(windows)]
fn launch_plugin(_env: &SpawnEnv<'_>, slot: &Slot, l: Launch<'_>) -> io::Result<Group> {
    use crate::platform::child::{spawn, Spawn};
    spawn(Spawn {
        exec: l.exec,
        args: l.args,
        vars: l.vars,
        work: l.work,
        stdout: l.stdout,
        control: l.control,
        container: l.sandbox.container.as_ref(),
        limits: &slot.prepared,
    })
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

/// Sandbox rules for one plugin; refuses a `strict` plugin when the system
/// cannot enforce them.
fn sandbox_for(
    env: &SpawnEnv<'_>,
    slot: &Slot,
    work: &Path,
) -> io::Result<crate::sandbox::Prepared> {
    use crate::sandbox::Prepared;
    if !env.cfg.sandbox {
        return Ok(Prepared::default());
    }
    let m = &slot.loaded.manifest;
    let support = env.isolation.sandbox;
    if let Some(missing) = support.missing().filter(|_| m.strict) {
        return Err(io::Error::other(format!("strict: kernel lacks {missing}")));
    }
    Prepared::build(support, &sandbox_rules(&slot.loaded, work)?)
}

/// Directories whose Unix sockets a plugin without `needs.net` must not
/// reach by path (faz-8/06d2 X1); each gets an empty tmpfs.
#[cfg(target_os = "linux")]
const HIDDEN_DIRS: [&str; 3] = ["/run", "/tmp", "/var/tmp"];

/// What to hide from a plugin and which of its paths to keep there: its
/// folder, executable, work folder and declared paths. A directory that is
/// a symlink (e.g. `/var/run`), or that a declared path contains, stays.
#[cfg(target_os = "linux")]
fn hidden_dirs(loaded: &Loaded, work: &Path) -> io::Result<Vec<crate::platform::child::HiddenDir>> {
    use crate::platform::child::{HiddenDir, Keep};
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    let c = |p: &Path| {
        CString::new(p.as_os_str().as_bytes())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))
    };
    let m = &loaded.manifest;
    let mut keep: Vec<PathBuf> = vec![
        std::path::absolute(loaded.dir())?,
        std::path::absolute(loaded.exec_path())?,
        std::path::absolute(work)?,
    ];
    keep.extend(m.needs.read.iter().chain(&m.needs.write).map(PathBuf::from));
    let mut out = Vec::new();
    for root in HIDDEN_DIRS.map(Path::new) {
        let is_dir = fs::symlink_metadata(root)
            .map(|md| md.is_dir())
            .unwrap_or(false);
        if !is_dir || keep.iter().any(|k| root.starts_with(k)) {
            continue;
        }
        let mut kept = Vec::new();
        for k in keep.iter().filter(|k| k.starts_with(root)) {
            let Ok(md) = fs::metadata(k) else { continue };
            let parents = k
                .ancestors()
                .skip(1)
                .take_while(|a| *a != root)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(c)
                .collect::<io::Result<Vec<_>>>()?;
            kept.push(Keep {
                path: c(k)?,
                parents,
                is_dir: md.is_dir(),
            });
        }
        // Outer paths first: an inner one is then mounted on top.
        kept.sort_by_key(|k| k.path.as_bytes().len());
        out.push(HiddenDir {
            root: c(root)?,
            keep: kept,
        });
    }
    Ok(out)
}

/// Refuses a declared path that goes through a symlink inside a folder the
/// plugin may write (faz-8/06d2 X5): the plugin could have planted it to
/// widen its own sandbox at the next start. Symlinks the plugin cannot
/// create (e.g. `/home` -> `/var/home`) are followed as before.
fn check_planted_symlinks(declared: &[PathBuf], writable: &[PathBuf]) -> io::Result<()> {
    for p in declared {
        for a in p.ancestors() {
            let planted = writable
                .iter()
                .any(|w| a.starts_with(w) && a != w.as_path());
            if planted && fs::symlink_metadata(a).is_ok_and(|md| md.file_type().is_symlink()) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!(
                        "declared path {} goes through {}, a symlink in a folder the plugin \
                         may write; declare the real path",
                        p.display(),
                        a.display()
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// The paths and rights a plugin's sandbox grants.
fn sandbox_rules(loaded: &Loaded, work: &Path) -> io::Result<crate::sandbox::Rules> {
    use crate::sandbox::{Rules, DEV_RW, SYSTEM_READ};
    let m = &loaded.manifest;
    let declared: Vec<PathBuf> = m
        .needs
        .read
        .iter()
        .chain(&m.needs.write)
        .map(PathBuf::from)
        .collect();
    let mut writable: Vec<PathBuf> = m.needs.write.iter().map(PathBuf::from).collect();
    writable.push(work.to_path_buf());
    check_planted_symlinks(&declared, &writable)?;
    let exec = std::path::absolute(loaded.exec_path())?;
    let mut read: Vec<PathBuf> = SYSTEM_READ.iter().map(PathBuf::from).collect();
    read.push(std::path::absolute(loaded.dir())?);
    read.push(exec);
    read.extend(m.needs.read.iter().map(PathBuf::from));
    let mut write: Vec<PathBuf> = DEV_RW.iter().map(PathBuf::from).collect();
    write.push(work.to_path_buf());
    write.extend(m.needs.write.iter().map(PathBuf::from));
    Ok(Rules {
        // Name and work folder: two runtimes' plugins of one name differ.
        name: format!("{}:{}", m.name, work.display()),
        list: vec!["/dev".into()],
        read,
        write,
        net: m.needs.net != Net::None,
        // Beside the work folder, out of the plugin's reach (X6).
        #[cfg(windows)]
        ledger: work.parent().map(|p| p.join(crate::sandbox::GRANTS_FILE)),
    })
}

/// What this kernel and process can enforce, as JSON (`serveslotd features`).
pub fn features_json() -> String {
    let s = crate::sandbox::probe();
    let (mode, why) = limits::detect(true);
    let cgroup = matches!(mode, Mode::Cgroup { .. });
    let release = kernel_release();
    format!(
        "{{\"kernel\": {release:?}, \"arch\": {:?}, \"root\": {}, {}, \"mount_namespace\": {}, \"net_namespace\": {}, \"user_namespace\": {}, \"cgroup_v2_memory\": {cgroup}, \"cgroup_note\": {:?}}}",
        std::env::consts::ARCH,
        is_root(),
        s.json_fields(),
        probe_mount_namespace(),
        probe_net_namespace(),
        crate::platform::child::UserNs::probe().is_some(),
        why.unwrap_or_default(),
    )
}

#[cfg(unix)]
fn kernel_release() -> String {
    rustix::system::uname()
        .release()
        .to_string_lossy()
        .into_owned()
}

/// Windows: the build number is enough to tell versions apart.
#[cfg(windows)]
fn kernel_release() -> String {
    std::process::Command::new("cmd")
        .args(["/c", "ver"])
        .output()
        .ok()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "windows".into())
}

/// True when the runtime runs as root (a system service): `RunAs::Auto`
/// then drops plugins to `nobody`, and serveslotd uses machine-wide folders.
#[cfg(unix)]
pub fn is_root() -> bool {
    rustix::process::getuid().is_root()
}

/// Windows has no root uid; plugins run as the runtime's user (a separate
/// low-rights identity comes with AppContainer, faz-3/04).
#[cfg(windows)]
pub fn is_root() -> bool {
    false
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// faz-8/06d2 X5: a symlink planted in a writable folder cannot widen
    /// the declared paths; one outside them (set up by the admin) can.
    #[test]
    fn planted_symlinks_are_refused() {
        let d = std::env::temp_dir().join(format!("serveslot-x5-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let (w, admin) = (d.join("data"), d.join("admin"));
        fs::create_dir_all(&w).unwrap();
        fs::create_dir_all(&admin).unwrap();
        std::os::unix::fs::symlink("/etc", w.join("etc")).unwrap();
        std::os::unix::fs::symlink(&w, admin.join("data-link")).unwrap();
        let writable = vec![w.clone()];
        let e = check_planted_symlinks(&[w.join("etc")], &writable).unwrap_err();
        assert!(e.to_string().contains("symlink"), "{e}");
        let e = check_planted_symlinks(&[w.join("etc/passwd")], &writable).unwrap_err();
        assert!(e.to_string().contains("symlink"), "{e}");
        check_planted_symlinks(&[w.clone(), w.join("plain")], &writable).unwrap();
        check_planted_symlinks(&[admin.join("data-link/x")], &writable).unwrap();
        let _ = fs::remove_dir_all(&d);
    }
}
