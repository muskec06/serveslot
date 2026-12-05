//! macOS memory limits: no cgroups, so `RLIMIT_DATA` only (memory, no CPU
//! limit). Measured and extended in faz-2/05.

use std::ffi::CString;
use std::path::PathBuf;

use crate::manifest::Limits;

/// How limits are enforced on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Never used on macOS (kept so callers match the Linux API).
    Cgroup { root: PathBuf },
    /// setrlimit (memory only).
    Rlimit,
}

/// What a spawned plugin must apply to itself before `exec`.
#[derive(Debug, Default, Clone)]
pub struct Prepared {
    /// Always `None` on macOS.
    pub cgroup_procs: Option<CString>,
    /// `RLIMIT_DATA` in bytes.
    pub data_limit: Option<u64>,
    pub cgroup_dir: Option<PathBuf>,
}

pub fn detect(_enable_cgroup: bool) -> (Mode, Option<String>) {
    (Mode::Rlimit, Some("macOS has no cgroups".into()))
}

pub fn prepare(mode: &Mode, _name: &str, limits: &Limits) -> Result<Prepared, String> {
    match mode {
        Mode::Rlimit => Ok(Prepared {
            data_limit: limits.memory_mb.map(|mb| u64::from(mb) * 1024 * 1024),
            ..Prepared::default()
        }),
        Mode::Cgroup { .. } => Err("cgroups are not available on macOS".into()),
    }
}

pub fn oom_kills(_p: &Prepared) -> u64 {
    0
}
