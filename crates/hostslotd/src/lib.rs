//! Hostslot daemon library: a thin server-side wrapper around the Edgeslot core
//! (`edgeslotd` crate, pinned git rev; D-003). Everything `hostslotd run` does is
//! here so it can be tested in-process.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub use edgeslotd::supervisor::{Config, State, Status, Supervisor};
use edgeslotd::{install, manifest};

/// Default state folder on servers.
pub const DEFAULT_STATE_DIR: &str = "/var/lib/hostslot";
/// Supervisor poll interval.
pub const TICK: Duration = Duration::from_millis(50);
/// How often installed slots are checked for a new `current` version.
pub const SYNC_EVERY: Duration = Duration::from_secs(1);

/// Server defaults: Edgeslot's isolation defaults with Hostslot's state folder.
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
pub fn run(
    dir: &Path,
    cfg: Config,
    stop: &AtomicBool,
    mut log: impl FnMut(&str),
) -> Result<(), Vec<String>> {
    let (mut sup, warnings) = start(dir, cfg)?;
    for w in warnings {
        log(&format!("warning: {w}"));
    }
    let mut last: Vec<Status> = Vec::new();
    let mut next_sync = Instant::now() + SYNC_EVERY;
    while !stop.load(Ordering::Relaxed) {
        sup.tick();
        if Instant::now() >= next_sync {
            next_sync += SYNC_EVERY;
            for msg in sup.sync_installed(dir) {
                log(&msg);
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
            last = now;
        }
        std::thread::sleep(TICK);
    }
    log("stopping");
    sup.shutdown();
    Ok(())
}
