//! Memory and CPU limits for plugins.
//!
//! Preferred: a cgroup v2 child group per plugin (`memory.max`, `cpu.max`).
//! That needs a delegated cgroup v2 subtree with the memory and cpu
//! controllers (e.g. a systemd unit with `Delegate=yes`). When that is not
//! available the runtime warns once and falls back to `RLIMIT_DATA`, which
//! caps private heap/stack memory only and cannot limit CPU.

use std::ffi::CString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::manifest::Limits;

/// How limits are enforced on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// cgroup v2 subtree owned by the runtime; plugins get `<root>/<name>`.
    /// `pids`: the pids controller is delegated (process limit enforced).
    Cgroup { root: PathBuf, pids: bool },
    /// setrlimit fallback (memory, processes).
    Rlimit,
}

/// What a spawned plugin must apply to itself before `exec`.
#[derive(Debug, Default, Clone)]
pub struct Prepared {
    /// `cgroup.procs` of the plugin's group; the child writes "0" into it.
    pub cgroup_procs: Option<CString>,
    /// `RLIMIT_DATA` in bytes.
    pub data_limit: Option<u64>,
    /// `RLIMIT_NPROC` when cgroups cannot limit processes (applied only to
    /// a plugin that runs as its own user; the count is per user).
    pub nproc_limit: Option<u64>,
    /// The plugin's cgroup folder, for reading `memory.events`.
    pub cgroup_dir: Option<PathBuf>,
}

/// Detects cgroup v2 and prepares a subtree; returns the mode and an
/// explanation when falling back to rlimits.
pub fn detect(enable_cgroup: bool) -> (Mode, Option<String>) {
    if !enable_cgroup {
        return (
            Mode::Rlimit,
            Some("cgroups disabled by configuration".into()),
        );
    }
    match setup_cgroup() {
        Ok((root, pids)) => (Mode::Cgroup { root, pids }, None),
        Err(why) => (Mode::Rlimit, Some(why)),
    }
}

fn setup_cgroup() -> Result<(PathBuf, bool), String> {
    let mounts = fs::read_to_string("/proc/self/mounts").map_err(|e| e.to_string())?;
    let mount = mounts
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (_, dir, ty) = (f.next()?, f.next()?, f.next()?);
            (ty == "cgroup2").then(|| PathBuf::from(dir))
        })
        .next()
        .ok_or("no cgroup v2 mount")?;
    let own = fs::read_to_string("/proc/self/cgroup").map_err(|e| e.to_string())?;
    let rel = own
        .lines()
        .find_map(|l| l.strip_prefix("0::"))
        .ok_or("process is not in a cgroup v2 hierarchy")?;
    let own_dir = mount.join(rel.trim_start_matches('/'));
    let controllers = fs::read_to_string(own_dir.join("cgroup.controllers"))
        .map_err(|e| format!("{}: {e}", own_dir.display()))?;
    for c in ["memory", "cpu"] {
        if !controllers.split_whitespace().any(|x| x == c) {
            return Err(format!("cgroup v2 controller '{c}' not delegated"));
        }
    }
    // cgroup v2 forbids processes in inner nodes: move ourselves into a leaf
    // first, then enable the controllers for the children.
    let leaf = own_dir.join("serveslotd");
    mkdir(&leaf)?;
    write(&leaf.join("cgroup.procs"), "0")?;
    write(&own_dir.join("cgroup.subtree_control"), "+memory +cpu")?;
    // Optional: without it the process limit falls back to RLIMIT_NPROC.
    let pids = controllers.split_whitespace().any(|x| x == "pids")
        && fs::write(own_dir.join("cgroup.subtree_control"), "+pids").is_ok();
    Ok((own_dir, pids))
}

fn mkdir(p: &Path) -> Result<(), String> {
    match fs::create_dir(p) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

fn write(p: &Path, v: &str) -> Result<(), String> {
    fs::write(p, v).map_err(|e| format!("{}: {e}", p.display()))
}

/// Prepares limits for one plugin.
pub fn prepare(mode: &Mode, name: &str, limits: &Limits) -> Result<Prepared, String> {
    let bytes = limits.memory_mb.map(|mb| u64::from(mb) * 1024 * 1024);
    let processes = u64::from(
        limits
            .processes
            .unwrap_or(crate::manifest::DEFAULT_PROCESSES),
    );
    match mode {
        Mode::Rlimit => Ok(Prepared {
            data_limit: bytes,
            nproc_limit: Some(processes),
            ..Prepared::default()
        }),
        Mode::Cgroup { root, pids } => {
            let dir = root.join(format!("slot-{name}"));
            mkdir(&dir)?;
            write(
                &dir.join("memory.max"),
                &bytes.map_or("max".into(), |b| b.to_string()),
            )?;
            // Swap may not be configured at all; ignore failures.
            let _ = fs::write(dir.join("memory.swap.max"), "0");
            let cpu = limits
                .cpu_percent
                .map_or("max 100000".into(), |p| format!("{} 100000", p * 1000));
            write(&dir.join("cpu.max"), &cpu)?;
            if *pids {
                write(&dir.join("pids.max"), &processes.to_string())?;
            }
            let procs = CString::new(
                dir.join("cgroup.procs")
                    .into_os_string()
                    .into_encoded_bytes(),
            )
            .map_err(|e| e.to_string())?;
            Ok(Prepared {
                cgroup_procs: Some(procs),
                data_limit: None,
                nproc_limit: (!*pids).then_some(processes),
                cgroup_dir: Some(dir),
            })
        }
    }
}

/// The warning shown when cgroup v2 is unavailable and a plugin asks for
/// limits.
pub const FALLBACK_NOTE: &str = "memory limited with RLIMIT_DATA, cpu limits not enforced";

/// Called on every supervisor tick for a running plugin. On Linux the
/// kernel enforces limits itself (cgroup or rlimit): nothing to do.
pub fn enforce(_g: &crate::platform::Group, _p: &Prepared) {}

/// Number of OOM kills recorded for a plugin's cgroup (0 if unknown).
/// Kills every process in the plugin's cgroup (Linux 5.14+ `cgroup.kill`),
/// including any that left its process group (faz-8/06d3 K3).
pub fn kill_all(p: &Prepared) {
    if let Some(dir) = &p.cgroup_dir {
        let _ = fs::write(dir.join("cgroup.kill"), "1");
    }
}

pub fn oom_kills(p: &Prepared) -> u64 {
    let Some(dir) = &p.cgroup_dir else { return 0 };
    fs::read_to_string(dir.join("memory.events"))
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("oom_kill "))
                .and_then(|v| v.trim().parse().ok())
        })
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rlimit_mode_converts_megabytes() {
        let l = Limits {
            memory_mb: Some(16),
            cpu_percent: Some(50),
            processes: None,
        };
        let p = prepare(&Mode::Rlimit, "x", &l).unwrap();
        assert_eq!(p.data_limit, Some(16 * 1024 * 1024));
        assert_eq!(
            p.nproc_limit,
            Some(u64::from(crate::manifest::DEFAULT_PROCESSES))
        );
        assert!(p.cgroup_procs.is_none());
    }

    #[test]
    fn detect_disabled_falls_back() {
        assert_eq!(detect(false).0, Mode::Rlimit);
    }
}
