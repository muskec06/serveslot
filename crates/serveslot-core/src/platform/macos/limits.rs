//! macOS memory limits (faz-2/05). There are no cgroups, and `RLIMIT_DATA`
//! / `RLIMIT_AS` do not cap what `mmap` (and so `malloc`) hands out on
//! Darwin. So the runtime watches each plugin itself: on every supervisor
//! tick it reads the main process's physical footprint (the figure
//! Activity Monitor shows as "Memory", `proc_pid_rusage`) and kills the
//! plugin's process group once it is over `memory_mb`; the exit is
//! reported as [`OutOfMemory`](crate::supervisor::Exit::OutOfMemory).
//!
//! Processes (faz-8/05b): macOS has no per-group process limit (its
//! `RLIMIT_NPROC` counts every process of the user), so the same tick
//! counts the plugin's process group and kills it once it holds more than
//! `limits.processes` ([`DEFAULT_PROCESSES`]) processes; the exit counts
//! as a crash. A child that leaves the group (`setpgid`) is not counted.
//!
//! Limits of this approach: the check runs once per tick (serveslotd:
//! 50 ms), so a fast allocator can overshoot by what it allocates in that
//! time; children of the plugin are not counted. CPU is not limited
//! (macOS offers no CPU share or quota for ordinary processes).

use std::ffi::CString;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use rustix::process::Pid;

use crate::manifest::{Limits, DEFAULT_PROCESSES};

/// How limits are enforced on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Never used on macOS (kept so callers match the Linux API).
    Cgroup { root: PathBuf },
    /// Memory watched by the runtime (see the module docs).
    Rlimit,
}

/// One plugin's limits.
#[derive(Debug, Default, Clone)]
pub struct Prepared {
    /// Always `None` on macOS.
    pub cgroup_procs: Option<CString>,
    /// Always `None` on macOS (RLIMIT_DATA is not enforced for mmap).
    pub data_limit: Option<u64>,
    /// Always `None` on macOS.
    pub nproc_limit: Option<u64>,
    pub cgroup_dir: Option<PathBuf>,
    /// Physical footprint limit in bytes.
    pub memory_limit: Option<u64>,
    /// Most processes in the plugin's process group (0: not watched).
    pub processes: u32,
    /// Kills by [`enforce`] so far.
    killed: Arc<AtomicU64>,
}

pub fn detect(_enable_cgroup: bool) -> (Mode, Option<String>) {
    (Mode::Rlimit, Some("macOS has no cgroups".into()))
}

/// The warning shown when a plugin asks for limits.
pub const FALLBACK_NOTE: &str =
    "memory watched by the runtime (physical footprint, checked every tick), cpu limits not enforced";

pub fn prepare(mode: &Mode, _name: &str, limits: &Limits) -> Result<Prepared, String> {
    match mode {
        Mode::Rlimit => Ok(Prepared {
            memory_limit: limits.memory_mb.map(|mb| u64::from(mb) * 1024 * 1024),
            processes: limits.processes.unwrap_or(DEFAULT_PROCESSES),
            ..Prepared::default()
        }),
        Mode::Cgroup { .. } => Err("cgroups are not available on macOS".into()),
    }
}

/// Plugins killed for their memory limit so far.
/// Nothing beyond the group or Job kill on this platform.
pub fn kill_all(_p: &Prepared) {}

pub fn oom_kills(p: &Prepared) -> u64 {
    p.killed.load(Ordering::Relaxed)
}

/// Physical footprint of `pid` in bytes.
#[allow(unsafe_code)]
pub fn footprint(pid: Pid) -> Option<u64> {
    // SAFETY: all-zero is valid for this plain C struct; the kernel fills
    // at most `size_of::<rusage_info_v2>()` bytes for flavor V2.
    let mut info: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    // SAFETY: FFI boundary; `info` is writable as a V2 rusage struct.
    let r = unsafe {
        libc::proc_pid_rusage(
            pid.as_raw_nonzero().get(),
            libc::RUSAGE_INFO_V2,
            (&mut info as *mut libc::rusage_info_v2).cast(),
        )
    };
    (r == 0).then_some(info.ri_phys_footprint)
}

/// Processes in process group `pgid`, counted up to `max + 1`.
#[allow(unsafe_code)]
pub fn group_size(pgid: Pid, max: u32) -> usize {
    let mut pids = vec![0 as libc::pid_t; max as usize + 1];
    let bytes = std::mem::size_of_val(pids.as_slice());
    // SAFETY: FFI boundary; `pids` is writable for `bytes` bytes and the
    // kernel writes at most that many.
    let n = unsafe {
        libc::proc_listpgrppids(
            pgid.as_raw_nonzero().get(),
            pids.as_mut_ptr().cast(),
            bytes as libc::c_int,
        )
    };
    // libproc's proc_listpgrppids returns a count of pids (it divides the
    // kernel's byte count itself).
    (n.max(0) as usize).min(pids.len())
}

/// Called on every supervisor tick for a running plugin: kills its process
/// group when it is over its memory or process limit.
pub fn enforce(g: &crate::platform::Group, p: &Prepared) {
    if let Some(limit) = p.memory_limit {
        if footprint(g.pgid()).is_some_and(|b| b > limit) {
            p.killed.fetch_add(1, Ordering::Relaxed);
            g.kill();
            return;
        }
    }
    if p.processes > 0 && group_size(g.pgid(), p.processes) > p.processes as usize {
        g.kill();
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::CommandExt;
    use std::process::Command;
    use std::time::Duration;

    #[test]
    fn group_size_counts_a_process_group() {
        let mut sh = Command::new("/bin/sh")
            .args(["-c", "sleep 30 & sleep 30 & wait"])
            .process_group(0)
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let pgid = rustix::process::Pid::from_raw(sh.id() as i32).unwrap();
        let n = super::group_size(pgid, 100);
        let capped = super::group_size(pgid, 1);
        let _ = rustix::process::kill_process_group(pgid, rustix::process::Signal::KILL);
        let _ = sh.wait();
        assert_eq!((n, capped), (3, 2), "sh and two sleeps; capped at max + 1");
    }
}
