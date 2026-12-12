//! Windows limits (faz-3/05, D-038): each plugin's Job object carries them.
//!
//! - `memory_mb`: `JOB_OBJECT_LIMIT_JOB_MEMORY`, the committed memory of
//!   every process in the job together. An allocation over it fails; the
//!   job also posts `JOB_OBJECT_MSG_JOB_MEMORY_LIMIT` to a completion port
//!   the runtime reads on every tick: it then ends the job and reports
//!   [`OutOfMemory`](crate::supervisor::Exit::OutOfMemory), whether or not
//!   the plugin survived its failed allocation.
//! - `cpu_percent`: a hard cap on the job's CPU rate. Windows counts the
//!   rate in shares of the whole machine; `cpu_percent` is a share of one
//!   core, so it is divided by the number of logical processors.
//! - `processes`: `JOB_OBJECT_LIMIT_ACTIVE_PROCESS` (faz-8/05b), the most
//!   processes alive in the job at once ([`DEFAULT_PROCESSES`] when not
//!   set); a create over it fails. Threads are not counted (unlike Linux).

#![allow(unsafe_code)]

use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::JobObjects::{
    JobObjectAssociateCompletionPortInformation, JobObjectCpuRateControlInformation,
    SetInformationJobObject, JOBOBJECT_ASSOCIATE_COMPLETION_PORT,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOB_OBJECT_CPU_RATE_CONTROL_ENABLE,
    JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP, JOB_OBJECT_LIMIT_ACTIVE_PROCESS,
    JOB_OBJECT_LIMIT_JOB_MEMORY,
};
use windows_sys::Win32::System::IO::{
    CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED,
};

use crate::manifest::{Limits, DEFAULT_PROCESSES};

/// Job notification: the job's memory limit was hit.
const JOB_OBJECT_MSG_JOB_MEMORY_LIMIT: u32 = 10;

/// How limits are enforced on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mode {
    /// Never used on Windows (kept so callers match the Linux API).
    Cgroup { root: PathBuf },
    /// Job object limits.
    Rlimit,
}

/// One plugin's limits and the port its jobs report to.
#[derive(Debug, Default, Clone)]
pub struct Prepared {
    /// Job memory limit in bytes.
    pub memory_limit: Option<u64>,
    /// Hard CPU cap in 1/100 % of the whole machine.
    pub cpu_rate: Option<u32>,
    /// Most live processes in the job.
    pub processes: u32,
    port: Option<Arc<OwnedHandle>>,
    /// Memory-limit notifications seen so far.
    killed: Arc<AtomicU64>,
}

/// Job objects are always there: nothing to fall back from.
pub fn detect(_enable_cgroup: bool) -> (Mode, Option<String>) {
    (Mode::Rlimit, None)
}

/// Shown only if [`detect`] reported a fallback (never on Windows).
pub const FALLBACK_NOTE: &str = "limits enforced by Job objects";

pub fn prepare(mode: &Mode, _name: &str, limits: &Limits) -> Result<Prepared, String> {
    if let Mode::Cgroup { .. } = mode {
        return Err("cgroups are not available on Windows".into());
    }
    let memory_limit = limits.memory_mb.map(|mb| u64::from(mb) * 1024 * 1024);
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get()) as u32;
    let cpu_rate = limits
        .cpu_percent
        .map(|p| (p * 100 / cpus).clamp(1, 10_000));
    let port = if memory_limit.is_some() {
        // SAFETY: FFI boundary; a new port not tied to any file.
        let h = unsafe {
            CreateIoCompletionPort(
                windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
                std::ptr::null_mut(),
                0,
                1,
            )
        };
        if h.is_null() {
            return Err(format!(
                "completion port: {}",
                std::io::Error::last_os_error()
            ));
        }
        // SAFETY: a fresh handle owned by nobody else.
        Some(Arc::new(unsafe { OwnedHandle::from_raw_handle(h) }))
    } else {
        None
    };
    Ok(Prepared {
        memory_limit,
        cpu_rate,
        processes: limits.processes.unwrap_or(DEFAULT_PROCESSES),
        port,
        killed: Arc::default(),
    })
}

/// Limit flags, job memory limit and active process limit for the job's
/// extended limits (set together with the runtime's own flags when the job
/// is created).
pub fn job_limits(p: &Prepared) -> (u32, usize, u32) {
    let (flag, memory) = match p.memory_limit {
        Some(b) => (JOB_OBJECT_LIMIT_JOB_MEMORY, b as usize),
        None => (0, 0),
    };
    // Prepared::default() (no limits prepared) means no process cap.
    if p.processes == 0 {
        return (flag, memory, 0);
    }
    (flag | JOB_OBJECT_LIMIT_ACTIVE_PROCESS, memory, p.processes)
}

/// Applies the CPU cap and connects the completion port to a new job.
pub fn attach(p: &Prepared, job: HANDLE) -> std::io::Result<()> {
    if let Some(rate) = p.cpu_rate {
        // SAFETY: an all-zero struct is a valid value.
        let mut info: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION = unsafe { std::mem::zeroed() };
        info.ControlFlags =
            JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP;
        info.Anonymous.CpuRate = rate;
        set(job, JobObjectCpuRateControlInformation, &info)?;
    }
    if let Some(port) = &p.port {
        let info = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
            CompletionKey: std::ptr::null_mut(),
            CompletionPort: port.as_raw_handle(),
        };
        set(job, JobObjectAssociateCompletionPortInformation, &info)?;
    }
    Ok(())
}

fn set<T>(job: HANDLE, class: i32, info: &T) -> std::io::Result<()> {
    // SAFETY: FFI boundary; `info` is the struct the class expects.
    let ok = unsafe {
        SetInformationJobObject(
            job,
            class,
            (info as *const T).cast(),
            std::mem::size_of::<T>() as u32,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Reads pending job notifications; returns how many memory-limit ones
/// arrived (also added to the count [`oom_kills`] reports).
fn drain(p: &Prepared) -> u64 {
    let Some(port) = &p.port else { return 0 };
    let mut hits = 0;
    loop {
        let (mut msg, mut key, mut ov) = (0u32, 0usize, std::ptr::null_mut::<OVERLAPPED>());
        // SAFETY: FFI boundary; valid port and out-pointers, no waiting.
        let ok = unsafe {
            GetQueuedCompletionStatus(port.as_raw_handle(), &mut msg, &mut key, &mut ov, 0)
        };
        if ok == 0 {
            break;
        }
        if msg == JOB_OBJECT_MSG_JOB_MEMORY_LIMIT {
            hits += 1;
        }
    }
    p.killed.fetch_add(hits, Ordering::Relaxed);
    hits
}

/// Memory-limit hits so far (the supervisor compares before and after an
/// exit to report it as out of memory).
/// Nothing beyond the group or Job kill on this platform.
pub fn kill_all(_p: &Prepared) {}

pub fn oom_kills(p: &Prepared) -> u64 {
    drain(p);
    p.killed.load(Ordering::Relaxed)
}

/// Called on every tick for a running plugin: ends its job once it hit
/// its memory limit.
pub fn enforce(g: &super::Group, p: &Prepared) {
    if drain(p) > 0 {
        g.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_percent_is_a_share_of_one_core() {
        let l = Limits {
            cpu_percent: Some(50),
            ..Limits::default()
        };
        let p = prepare(&Mode::Rlimit, "x", &l).unwrap();
        let cpus = std::thread::available_parallelism().unwrap().get() as u32;
        assert_eq!(p.cpu_rate, Some((5000 / cpus).max(1)));
        assert!(p.port.is_none());
    }
}
