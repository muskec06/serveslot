//! Serveslot daemon library: a thin server-side wrapper around
//! `serveslot-core`. Everything `serveslotd run` does is
//! here so it can be tested in-process.

#[cfg(unix)]
pub mod launchd;
pub mod package;
#[cfg(unix)]
pub mod systemd;
// Windows: no systemd or syslog; the service and event log are in winservice.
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

/// Default state folder on servers.
#[cfg(unix)]
pub const DEFAULT_STATE_DIR: &str = "/var/lib/serveslot/state";
/// Default state folder on Windows (machine-wide program data).
#[cfg(windows)]
pub const DEFAULT_STATE_DIR: &str = r"C:\ProgramData\Serveslot\state";
/// Supervisor poll interval.
pub const TICK: Duration = Duration::from_millis(50);
/// How often installed slots are checked for a new `current` version.
pub const SYNC_EVERY: Duration = Duration::from_secs(1);

/// Server defaults: the core's isolation defaults with Serveslot's state folder.
pub fn server_config(state_dir: Option<PathBuf>) -> Config {
    Config {
        state_dir: state_dir.unwrap_or_else(|| PathBuf::from(DEFAULT_STATE_DIR)),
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
    if !report.is_ok() {
        return Err(report.errors.iter().map(|e| e.to_string()).collect());
    }
    let mut warnings: Vec<String> = report.warnings.iter().map(|w| w.to_string()).collect();
    let (mut sup, w) = Supervisor::new(cfg, report.loaded).map_err(|e| vec![e.to_string()])?;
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
    mut log: impl FnMut(&str),
) -> Result<(), Vec<String>> {
    let mut msgs = Vec::new();
    let mut runtime = runtime_root.map(|root| {
        let (rt, action) = selfupdate::Runtime::start(root, &mut msgs);
        (rt, action)
    });
    for m in msgs.drain(..) {
        log(&m);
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
    let (mut sup, warnings) = start(dir, cfg)?;
    for w in warnings {
        log(&format!("warning: {w}"));
    }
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
        if let Some(every) = watchdog {
            if Instant::now() >= next_watchdog {
                next_watchdog = Instant::now() + every;
                let _ = systemd::notify("WATCHDOG=1");
            }
        }
        std::thread::sleep(TICK);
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

/// Windows cannot replace a running process image; the runtime's own
/// update there goes through the Windows service (faz-3/06c).
#[cfg(windows)]
fn exec_self(bin: &Path) -> String {
    format!(
        "cannot switch to {}: replacing the running runtime is not supported on Windows yet",
        bin.display()
    )
}
