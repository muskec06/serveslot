//! Windows limits: not enforced yet. Job object memory and CPU-rate limits
//! come with faz-3/05; a plugin asking for limits starts with a warning.

use std::path::PathBuf;

use crate::manifest::Limits;

/// How limits are enforced on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Never used on Windows (kept so callers match the Linux API).
    Cgroup { root: PathBuf },
    /// Not enforced (faz-3/05: Job object limits).
    Rlimit,
}

/// One plugin's limits.
#[derive(Debug, Default, Clone)]
pub struct Prepared {}

pub fn detect(_enable_cgroup: bool) -> (Mode, Option<String>) {
    (Mode::Rlimit, Some("Windows has no cgroups".into()))
}

/// The warning shown when a plugin asks for limits.
pub const FALLBACK_NOTE: &str =
    "memory and cpu limits not enforced on Windows yet (Job object limits: faz-3/05)";

pub fn prepare(mode: &Mode, _name: &str, _limits: &Limits) -> Result<Prepared, String> {
    match mode {
        Mode::Rlimit => Ok(Prepared {}),
        Mode::Cgroup { .. } => Err("cgroups are not available on Windows".into()),
    }
}

pub fn oom_kills(_p: &Prepared) -> u64 {
    0
}

pub fn enforce(_g: &super::Group, _p: &Prepared) {}
