//! The runtime's own update (faz-1/06b).
//!
//! The runtime is installed like a plugin, with `serveslotd install
//! serveslotd.slot --root <runtime-root>`: `<runtime-root>/serveslotd/
//! <version>/serveslotd` plus `current`/`previous`, and the service starts
//! `<runtime-root>/serveslotd/current/serveslotd run ... --runtime-root
//! <runtime-root>`.
//!
//! A running daemon notices that `current` names another version. It runs
//! `<new> --version` (must answer `serveslotd ...`); if that fails, `current`
//! goes back and nothing stops. Otherwise it writes a trial file, stops its
//! plugins and `execve`s the new binary (same pid, same arguments). Every
//! start counts an attempt in the trial file: a version that starts a
//! second time while on trial crashed (the service manager restarted it),
//! so it points `current` back at `previous` and execs that. A version that
//! runs `health.stable_seconds` of its runtime manifest ends the trial
//! and is written to `good`. A version installed while the daemon was down
//! (no trial file) that is not `good` and has a `previous` to go back to
//! starts on trial too (faz-8/06f P5).
//! Plugins are not handed over: they are stopped and started again.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::install::{self, CURRENT, PREVIOUS};

/// Slot name of the runtime under the runtime root.
pub const NAME: &str = "serveslotd";
const TRIAL: &str = "trial";
/// The last version that ended its trial (or ran before trials were kept).
const GOOD: &str = "good";

/// File name of the runtime binary in a version folder (`serveslotd`,
/// `serveslotd.exe` on Windows).
pub fn bin_name() -> String {
    format!("{NAME}{}", std::env::consts::EXE_SUFFIX)
}

use install::read_link;

/// What the caller must do after [`Runtime::start`] or [`Runtime::poll`].
#[derive(Debug, PartialEq)]
pub enum Action {
    Continue,
    /// Stop plugins and exec this binary with the same arguments.
    Exec(PathBuf),
}

/// The runtime's own slot, as seen by the running daemon.
pub struct Runtime {
    slot: PathBuf,
    /// The version `current` named when this process started.
    running: Option<String>,
    /// End of this version's trial, if it is on one.
    trial_until: Option<Instant>,
    /// A version that was refused; not tried again until `current` changes.
    refused: Option<String>,
}

fn write_trial(slot: &Path, version: &str, attempts: u32) -> Result<(), String> {
    let tmp = slot.join("trial.new");
    crate::osutil::write_synced(&tmp, format!("{version} {attempts}\n").as_bytes())
        .and_then(|()| crate::osutil::rename(&tmp, &slot.join(TRIAL)))
        .and_then(|()| crate::osutil::sync_dir(slot))
        .map_err(|e| format!("{}: {e}", tmp.display()))
}

fn read_trial(slot: &Path) -> Option<(String, u32)> {
    let t = fs::read_to_string(slot.join(TRIAL)).ok()?;
    let (v, n) = t.trim().split_once(' ')?;
    Some((v.to_string(), n.parse().ok()?))
}

fn read_good(slot: &Path) -> Option<String> {
    fs::read_to_string(slot.join(GOOD))
        .ok()
        .map(|t| t.trim().to_string())
}

fn write_good(slot: &Path, version: &str) -> Result<(), String> {
    crate::osutil::write_replace(&slot.join(GOOD), format!("{version}\n").as_bytes(), 0o644)
        .map_err(|e| format!("{}: {e}", slot.join(GOOD).display()))
}

fn stable_seconds(slot: &Path, version: &str) -> u64 {
    let file = slot.join(version).join(crate::manifest::MANIFEST_FILE);
    crate::manifest::load(&file).map_or(30, |l| l.manifest.health.stable_seconds.into())
}

impl Runtime {
    /// Call first thing in `run`. Handles a trial in progress: counts this
    /// start and rolls back if the version already failed once.
    pub fn start(root: &Path, log: &mut Vec<String>) -> (Self, Action) {
        let slot = root.join(NAME);
        let running = read_link(&slot, CURRENT);
        let mut rt = Self {
            slot: slot.clone(),
            running: running.clone(),
            trial_until: None,
            refused: None,
        };
        let Some(v) = running else {
            return (rt, Action::Continue);
        };
        let mut trial = read_trial(&slot);
        if trial.is_none() {
            // Installed while no daemon ran: nobody started a trial (P5).
            let prev = read_link(&slot, PREVIOUS).filter(|p| *p != v);
            if prev.is_some() && read_good(&slot).as_deref() != Some(v.as_str()) {
                log.push(format!(
                    "runtime {v}: new since the last run, starting its trial"
                ));
                trial = Some((v.clone(), 0));
            }
        }
        match trial {
            Some((tv, attempts)) if tv == v => {
                if attempts >= 1 {
                    let prev = read_link(&slot, PREVIOUS).filter(|p| *p != v);
                    let _ = fs::remove_file(slot.join(TRIAL));
                    if let Some(prev) = prev {
                        let why = "the new runtime stopped during its trial";
                        log.push(format!("runtime {v}: {why}; rolling back to {prev}"));
                        let res = install::rollback(&slot, &prev).and_then(|()| {
                            install::write_status(&slot, "rolled_back", &v, &prev, why)
                        });
                        match res {
                            Ok(()) => {
                                rt.running = Some(prev.clone());
                                return (rt, Action::Exec(slot.join(&prev).join(bin_name())));
                            }
                            Err(e) => log.push(format!("runtime rollback failed: {e}")),
                        }
                    }
                } else if let Err(e) = write_trial(&slot, &v, attempts + 1) {
                    log.push(format!("runtime trial: {e}"));
                }
                let secs = stable_seconds(&slot, &v);
                rt.trial_until = Some(Instant::now() + Duration::from_secs(secs));
                log.push(format!("runtime {v}: on trial for {secs} s"));
            }
            Some(_) => {
                let _ = fs::remove_file(slot.join(TRIAL));
            }
            None => {}
        }
        (rt, Action::Continue)
    }

    /// The version this process runs, as `current` named it at start.
    pub fn running(&self) -> Option<&str> {
        self.running.as_deref()
    }

    /// Call periodically: ends a passed trial; returns `Exec` when a new
    /// version was installed and answers `--version`.
    pub fn poll(&mut self, log: &mut Vec<String>) -> Action {
        if self.trial_until.is_some_and(|t| Instant::now() >= t) {
            self.trial_until = None;
            let _ = fs::remove_file(self.slot.join(TRIAL));
            let v = self.running.clone().unwrap_or_default();
            if let Err(e) = write_good(&self.slot, &v) {
                log.push(format!("runtime {v}: {e}"));
            }
            let _ = install::write_status(&self.slot, "ok", &v, &v, "healthy");
            log.push(format!("runtime {v}: healthy, kept"));
        }
        let Some(cur) = read_link(&self.slot, CURRENT) else {
            return Action::Continue;
        };
        if Some(&cur) == self.running.as_ref() || Some(&cur) == self.refused.as_ref() {
            return Action::Continue;
        }
        let bin = self.slot.join(&cur).join(bin_name());
        match preflight(&bin) {
            Ok(line) => match write_trial(&self.slot, &cur, 0) {
                Ok(()) => {
                    log.push(format!(
                        "runtime {} -> {cur} ({line}): restarting",
                        self.running.as_deref().unwrap_or("?")
                    ));
                    Action::Exec(bin)
                }
                Err(e) => {
                    log.push(format!("runtime {cur}: not applied: {e}"));
                    self.refused = Some(cur);
                    Action::Continue
                }
            },
            Err(why) => {
                log.push(format!("runtime {cur}: not applied: {why}"));
                if let Some(run) = &self.running {
                    let res = install::rollback(&self.slot, run).and_then(|()| {
                        install::write_status(&self.slot, "not_applied", &cur, run, &why)
                    });
                    if let Err(e) = res {
                        log.push(format!("runtime: cannot restore current: {e}"));
                    }
                }
                self.refused = Some(cur);
                Action::Continue
            }
        }
    }

    /// The exec failed: the old process goes on; `current` goes back.
    pub fn exec_failed(&mut self, bin: &Path, err: &str, log: &mut Vec<String>) {
        let tried = bin
            .parent()
            .and_then(Path::file_name)
            .map(|v| v.to_string_lossy().into_owned())
            .unwrap_or_default();
        log.push(format!("runtime {tried}: exec failed: {err}"));
        let _ = fs::remove_file(self.slot.join(TRIAL));
        if let Some(run) = &self.running {
            let _ = install::rollback(&self.slot, run);
            let _ = install::write_status(&self.slot, "not_applied", &tried, run, err);
        }
        self.refused = Some(tried);
    }
}

/// `<bin> --version` must exit 0 within 10 s and print `serveslotd ...`.
fn preflight(bin: &Path) -> Result<String, String> {
    let mut child = Command::new(bin)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{}: {e}", bin.display()))?;
    let end = Instant::now() + Duration::from_secs(10);
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s;
        }
        if Instant::now() >= end {
            let _ = child.kill();
            let _ = child.wait();
            return Err("--version did not answer within 10 s".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut out = String::new();
    if let Some(mut o) = child.stdout.take() {
        use std::io::Read;
        let _ = o.read_to_string(&mut out);
    }
    let line = out.lines().next().unwrap_or("").to_string();
    if !status.success() || !line.starts_with("serveslotd ") {
        return Err(format!("--version answered {line:?} ({status})"));
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot_with(dir: &Path, current: &str, previous: &str) -> PathBuf {
        let slot = dir.join(NAME);
        let _ = fs::remove_dir_all(dir);
        for v in ["1", "2"] {
            fs::create_dir_all(slot.join(v)).unwrap();
        }
        crate::osutil::write_pointer(current, &slot.join(CURRENT)).unwrap();
        crate::osutil::write_pointer(previous, &slot.join(PREVIOUS)).unwrap();
        slot
    }

    /// faz-8/06f P5: a runtime version installed while the daemon was down
    /// is on trial at its first start and rolled back if it starts again.
    #[test]
    fn a_version_installed_while_down_is_on_trial() {
        let dir = std::env::temp_dir().join(format!("serveslot-p5-{}", std::process::id()));
        let slot = slot_with(&dir, "2", "1");
        write_good(&slot, "1").unwrap();
        let mut log = Vec::new();
        let (rt, act) = Runtime::start(&dir, &mut log);
        assert_eq!(act, Action::Continue);
        assert!(rt.trial_until.is_some(), "{log:?}");
        assert_eq!(read_trial(&slot), Some(("2".into(), 1)));
        // The service manager starts it again: it crashed during its trial.
        let (_, act) = Runtime::start(&dir, &mut log);
        assert_eq!(
            act,
            Action::Exec(slot.join("1").join(bin_name())),
            "{log:?}"
        );
        assert_eq!(read_link(&slot, CURRENT).as_deref(), Some("1"));

        // A version that already ended its trial is not tried again.
        let slot = slot_with(&dir, "2", "1");
        write_good(&slot, "2").unwrap();
        let (rt, _) = Runtime::start(&dir, &mut log);
        assert!(rt.trial_until.is_none());
        // Nothing to go back to: no trial either.
        let slot = slot_with(&dir, "2", "2");
        let (rt, _) = Runtime::start(&dir, &mut log);
        assert!(rt.trial_until.is_none());
        assert!(read_trial(&slot).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
