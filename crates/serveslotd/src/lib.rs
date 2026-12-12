//! Serveslot daemon library: a thin server-side wrapper around
//! `serveslot-core`. Everything `serveslotd run` does is
//! here so it can be tested in-process.

#[cfg(unix)]
pub mod launchd;
pub mod package;
pub mod paths;
pub mod status;
#[cfg(unix)]
pub mod systemd;
// Windows: no systemd or syslog; the service and event log are in winservice.
#[cfg(windows)]
pub mod handoff;
#[cfg(windows)]
#[path = "service_none.rs"]
pub mod systemd;
#[cfg(windows)]
pub mod winservice;
#[cfg(windows)]
pub use systemd as launchd;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub use serveslot_core::supervisor::{Config, State, Status, Supervisor};
use serveslot_core::{install, manifest, selfupdate};

/// Default state folder on servers (as root; other users: `paths`).
#[cfg(unix)]
pub const DEFAULT_STATE_DIR: &str = "/var/lib/serveslot/state";
/// Default state folder on Windows (machine-wide program data).
#[cfg(windows)]
pub const DEFAULT_STATE_DIR: &str = r"C:\ProgramData\Serveslot\state";
/// Supervisor poll interval while something is pending (a plugin being
/// reaped, memory limits polled); see [`IDLE_MAX`] otherwise.
pub const TICK: Duration = Duration::from_millis(50);
/// Longest sleep when nothing is pending (faz-6/05): child exits, signals
/// and status clients wake the loop at once, timers are waited for.
pub const IDLE_MAX: Duration = Duration::from_secs(1);
/// How often installed slots are checked for a new `current` version.
pub const SYNC_EVERY: Duration = Duration::from_secs(1);

/// Server defaults: the core's isolation defaults with Serveslot's state folder.
pub fn server_config(state_dir: Option<PathBuf>) -> Config {
    Config {
        state_dir: state_dir.unwrap_or_else(|| paths::defaults().state),
        cgroup_always: true,
        ..Config::default()
    }
}

/// Validates every manifest in `dir`. Returns the error lines (empty = ok).
pub fn check(dir: &Path) -> Vec<String> {
    let report = manifest::check_dir(dir);
    report.errors.iter().map(|e| e.to_string()).collect()
}

/// Recovers interrupted installs, loads `dir` and starts every plugin.
/// Returns the running supervisor and warnings.
pub fn start(dir: &Path, cfg: Config) -> Result<(Supervisor, Vec<String>), Vec<String>> {
    install::recover(dir).map_err(|e| vec![format!("recovering {}: {e}", dir.display())])?;
    let report = manifest::check_dir(dir);
    let mut warnings: Vec<String> = report.warnings.iter().map(|w| w.to_string()).collect();
    // A slot that cannot run is skipped and reported; the others start.
    let (loaded, errors) = manifest::usable(report);
    if loaded.is_empty() && !errors.is_empty() {
        return Err(errors.iter().map(|e| e.to_string()).collect());
    }
    warnings.extend(errors.iter().map(|e| format!("skipped: {e}")));
    let (mut sup, w) = Supervisor::new(cfg, loaded).map_err(|e| vec![e.to_string()])?;
    warnings.extend(w);
    sup.start_all();
    Ok((sup, warnings))
}

/// Runs plugins in `dir` until `stop` is set; `log` receives state changes and
/// runtime messages. Shuts every plugin down before returning.
///
/// Under systemd: `READY=1` once every plugin is started, `WATCHDOG=1` at half
/// the unit's `WatchdogSec`, `STOPPING=1` on the way out, and plugin output
/// forwarded to journald with the plugin's name as identifier.
pub fn run(
    dir: &Path,
    cfg: Config,
    stop: &AtomicBool,
    log: impl FnMut(&str),
) -> Result<(), Vec<String>> {
    run_with_runtime(dir, cfg, stop, None, log)
}

/// [`run`], and with `runtime_root` the daemon follows its own installed
/// slot (`<root>/serveslotd/current`, see [`serveslot_core::selfupdate`]):
/// a new version that answers `--version` replaces this process by
/// `execve` (same pid, same arguments; plugins are stopped first and
/// started again by the new process); a version that stops during its
/// trial is rolled back when the service manager starts it again.
pub fn run_with_runtime(
    dir: &Path,
    cfg: Config,
    stop: &AtomicBool,
    runtime_root: Option<&Path>,
    log: impl FnMut(&str),
) -> Result<(), Vec<String>> {
    run_observed(dir, cfg, stop, runtime_root, &Observe::default(), log)
}

/// Observability options of [`run_observed`] (faz-5/03).
#[derive(Debug, Clone)]
pub struct Observe {
    /// Answer `serveslotd status` on `<state dir>/serveslotd.sock` (Unix).
    pub control: bool,
    /// Rewrite this Prometheus text file every [`status::METRICS_EVERY`].
    pub metrics_file: Option<PathBuf>,
}

impl Default for Observe {
    fn default() -> Self {
        Self {
            control: cfg!(unix),
            metrics_file: None,
        }
    }
}

/// [`run_with_runtime`] with observability options.
pub fn run_observed(
    dir: &Path,
    cfg: Config,
    stop: &AtomicBool,
    runtime_root: Option<&Path>,
    observe: &Observe,
    mut log: impl FnMut(&str),
) -> Result<(), Vec<String>> {
    // Windows: unless launched by one, this process is the launcher of the
    // current version (handoff.rs); trials are counted by the version.
    #[cfg(windows)]
    if let Some(root) = runtime_root {
        if !handoff::is_child() {
            if let Some(bin) = handoff::current_bin(root) {
                let file = std::env::var_os(handoff::LOG_FILE_ENV).map(PathBuf::from);
                return match handoff::launch(&bin, root, stop, file.as_deref(), &mut log) {
                    Ok(0) => Ok(()),
                    Ok(code) => Err(vec![format!("runtime exited with code {code}")]),
                    Err(e) => Err(vec![format!("cannot start the runtime: {e}")]),
                };
            }
        }
    }
    let mut msgs = Vec::new();
    let mut runtime = runtime_root.map(|root| {
        let (rt, action) = selfupdate::Runtime::start(root, &mut msgs);
        (rt, action)
    });
    for m in msgs.drain(..) {
        log(&m);
    }
    if let Some((rt, action)) = &runtime {
        // After a rollback this process hands over to the previous
        // version at once: it does not run as that version (faz-3/07d).
        let v = rt.running().unwrap_or("?");
        let pid = std::process::id();
        log(&match action {
            selfupdate::Action::Exec(_) => {
                format!("rolled back: handing over to runtime {v} (pid {pid})")
            }
            selfupdate::Action::Continue => format!("runtime {v} running (pid {pid})"),
        });
        if let Some(e) = test_fail_hook(rt.running(), &cfg.state_dir) {
            return Err(vec![e]);
        }
    }
    if let Some((rt, selfupdate::Action::Exec(bin))) = &mut runtime {
        // Rolling back before any plugin started.
        let err = exec_self(bin);
        rt.exec_failed(bin, &err, &mut msgs);
        for m in msgs.drain(..) {
            log(&m);
        }
    }
    let mut runtime = runtime.map(|(rt, _)| rt);
    let mut cfg = cfg;
    if cfg.line_sink.is_none() {
        cfg.line_sink = systemd::journal_sink().or_else(launchd::syslog_sink);
    }
    let state_dir = cfg.state_dir.clone();
    let (mut sup, warnings) = start(dir, cfg)?;
    for w in warnings {
        log(&format!("warning: {w}"));
    }
    let (observer, warnings) = status::Observer::new(&sup);
    for w in warnings {
        log(&format!("warning: {w}"));
    }
    #[cfg(unix)]
    let control = if observe.control {
        match status::ControlSocket::bind(&state_dir) {
            Ok(c) => Some(c),
            Err(e) => {
                log(&format!("warning: status socket: {e}"));
                None
            }
        }
    } else {
        None
    };
    #[cfg(not(unix))]
    let _ = &state_dir;
    #[cfg(unix)]
    let wake = wake::Wake::new().map_err(|e| vec![format!("wake-up pipe: {e}")])?;
    let mut next_metrics = Instant::now();
    let mut metrics_failed = false;
    let watchdog = systemd::watchdog_interval();
    let mut next_watchdog = Instant::now();
    let _ = systemd::notify(&format!(
        "READY=1\nSTATUS={} plugins started",
        sup.status().len()
    ));
    let mut last: Vec<Status> = Vec::new();
    let mut next_sync = Instant::now() + SYNC_EVERY;
    while !stop.load(Ordering::Relaxed) {
        sup.tick();
        if Instant::now() >= next_sync {
            next_sync += SYNC_EVERY;
            for msg in sup.sync_installed(dir) {
                log(&msg);
            }
            if let Some(rt) = &mut runtime {
                let action = rt.poll(&mut msgs);
                for m in msgs.drain(..) {
                    log(&m);
                }
                if let selfupdate::Action::Exec(bin) = action {
                    let _ = systemd::notify("RELOADING=1\nSTATUS=updating the runtime");
                    sup.shutdown();
                    let err = exec_self(&bin);
                    rt.exec_failed(&bin, &err, &mut msgs);
                    for m in msgs.drain(..) {
                        log(&m);
                    }
                    sup.start_all();
                    let _ = systemd::notify("READY=1");
                }
            }
        }
        let now = sup.status();
        if now != last {
            for s in now.iter().filter(|s| !last.contains(*s)) {
                log(&format!(
                    "{} {:?} (restarts {})",
                    s.name, s.state, s.restarts
                ));
            }
            let running = now
                .iter()
                .filter(|s| matches!(s.state, State::Running { .. }))
                .count();
            let _ = systemd::notify(&format!("STATUS={running}/{} plugins running", now.len()));
            last = now;
        }
        #[cfg(unix)]
        if let Some(c) = &control {
            c.serve(|json| {
                let snap = observer.snapshot(&sup);
                if json {
                    snap.to_json() + "\n"
                } else {
                    snap.to_text()
                }
            });
        }
        if let Some(path) = &observe.metrics_file {
            if Instant::now() >= next_metrics {
                next_metrics = Instant::now() + status::METRICS_EVERY;
                let text = observer.snapshot(&sup).to_prometheus();
                match status::write_atomic(path, &text) {
                    Ok(()) => metrics_failed = false,
                    Err(e) if !metrics_failed => {
                        metrics_failed = true;
                        log(&format!("warning: metrics file {}: {e}", path.display()));
                    }
                    Err(_) => {}
                }
            }
        }
        if let Some(every) = watchdog {
            if Instant::now() >= next_watchdog {
                next_watchdog = Instant::now() + every;
                let _ = systemd::notify("WATCHDOG=1");
            }
        }
        let mut until = next_sync;
        if observe.metrics_file.is_some() {
            until = until.min(next_metrics);
        }
        if watchdog.is_some() {
            until = until.min(next_watchdog);
        }
        if let Some(t) = sup.next_wakeup(TICK) {
            until = until.min(t);
        }
        let wait = until
            .saturating_duration_since(Instant::now())
            .min(IDLE_MAX);
        #[cfg(unix)]
        wake.wait(control.as_ref().map(|c| c.fd()), wait);
        #[cfg(not(unix))]
        std::thread::sleep(wait.min(TICK));
    }
    let _ = systemd::notify("STOPPING=1");
    log("stopping");
    sup.shutdown();
    Ok(())
}

/// Replaces this process by `bin` with the same arguments (pid kept).
/// Returns only on failure, with the error text.
#[cfg(unix)]
fn exec_self(bin: &Path) -> String {
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new(bin)
        .args(std::env::args_os().skip(1))
        .exec();
    err.to_string()
}

/// Windows cannot replace a running process image: a version started by
/// the launcher exits with [`handoff::HANDOFF_EXIT`] (its plugins are
/// already stopped) and the launcher starts the version `current` names.
/// Without a launcher (no version was installed when serveslotd started)
/// the switch fails and the running version goes on.
#[cfg(windows)]
fn exec_self(bin: &Path) -> String {
    if handoff::is_child() {
        std::process::exit(handoff::HANDOFF_EXIT);
    }
    format!(
        "cannot switch to {} without a launcher: restart serveslotd",
        bin.display()
    )
}

/// Environment variable of the test hook below.
pub const TEST_FAIL_ENV: &str = "SERVESLOT_TEST_FAIL_VERSION";

/// Test hook: with `SERVESLOT_TEST_FAIL_VERSION=<v>`, runtime version `v`
/// fails its first start (after counting its trial attempt), as a broken
/// release would; a marker in the state folder makes later starts normal.
fn test_fail_hook(running: Option<&str>, state_dir: &Path) -> Option<String> {
    let v = std::env::var(TEST_FAIL_ENV).ok()?;
    if Some(v.as_str()) != running {
        return None;
    }
    let marker = state_dir.join(format!("test-failed-{v}"));
    if marker.exists() {
        return None;
    }
    let _ = std::fs::create_dir_all(state_dir);
    let _ = std::fs::write(&marker, "");
    Some(format!(
        "{TEST_FAIL_ENV}: runtime {v} fails its first start (test hook)"
    ))
}

/// Sleeps of the main loop that end early on what needs it: a child exit,
/// a stop signal, a status client (faz-6/05).
#[cfg(unix)]
mod wake {
    use std::io;
    use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    pub struct Wake {
        read: UnixStream,
        _write: OwnedFd,
    }

    impl Wake {
        pub fn new() -> io::Result<Self> {
            let (read, write) = UnixStream::pair()?;
            read.set_nonblocking(true)?;
            write.set_nonblocking(true)?;
            for sig in [
                signal_hook::consts::SIGCHLD,
                signal_hook::consts::SIGTERM,
                signal_hook::consts::SIGINT,
            ] {
                signal_hook::low_level::pipe::register(sig, write.try_clone()?)?;
            }
            Ok(Self {
                read,
                _write: write.into(),
            })
        }

        /// Returns after `timeout`, or sooner when a signal arrived or
        /// `extra` is readable.
        #[allow(unsafe_code)]
        pub fn wait(&self, extra: Option<BorrowedFd<'_>>, timeout: Duration) {
            let mut fds = [
                libc::pollfd {
                    fd: self.read.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: extra.map_or(-1, |f| f.as_raw_fd()),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            let ms = timeout.as_millis().min(i32::MAX as u128) as libc::c_int;
            // SAFETY: `fds` is a valid array of two pollfd for the call;
            // a negative fd is ignored by poll(2).
            unsafe { libc::poll(fds.as_mut_ptr(), 2, ms) };
            let mut sink = [0u8; 64];
            while io::Read::read(&mut &self.read, &mut sink).is_ok_and(|n| n > 0) {}
        }
    }
}
