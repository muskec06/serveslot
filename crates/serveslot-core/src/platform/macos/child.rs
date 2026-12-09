//! macOS: preparing a plugin process between fork and exec (session,
//! rlimit, control fd, user switch) and process housekeeping. There are no
//! namespaces, no PDEATHSIG and no subreaper; /dev and the network are
//! restricted by the Seatbelt profile instead (see `sandbox`).

use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

use rustix::process::Pid;

/// macOS has no OOM score; memory pressure is handled by jetsam.
pub fn protect_from_oom_killer() {}

/// macOS has no subreaper: orphans of plugins go to launchd. The runtime
/// still stops whole process groups (each plugin is a session leader).
pub fn become_subreaper() -> io::Result<()> {
    Ok(())
}

/// A pipe whose ends are both close-on-exec (plugin stdout/stderr).
pub fn cloexec_pipe() -> io::Result<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
    // No pipe2 on macOS: the flag is set right after creation. A plugin
    // spawned by another thread in between could inherit these ends; the
    // runtime spawns plugins from one thread.
    let (rd, wr) = rustix::pipe::pipe()?;
    for fd in [&rd, &wr] {
        let flags = rustix::io::fcntl_getfd(fd)?;
        rustix::io::fcntl_setfd(fd, flags | rustix::io::FdFlags::CLOEXEC)?;
    }
    Ok((rd, wr))
}

/// Sets close-on-exec on every fd of this process above stderr (see the
/// Linux version for why).
pub fn mark_inherited_cloexec() {
    let Ok(dir) = std::fs::read_dir("/dev/fd") else {
        return;
    };
    let fds: Vec<i32> = dir
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
        .filter(|fd| *fd > 2)
        .collect();
    for fd in fds {
        set_cloexec(fd);
    }
}

#[allow(unsafe_code)]
fn set_cloexec(fd: i32) {
    // SAFETY: only borrowed for one fcntl; if the fd was closed in the
    // meantime the call fails with EBADF and nothing happens.
    let fd = unsafe { std::os::fd::BorrowedFd::borrow_raw(fd) };
    if let Ok(flags) = rustix::io::fcntl_getfd(fd) {
        let _ = rustix::io::fcntl_setfd(fd, flags | rustix::io::FdFlags::CLOEXEC);
    }
}

/// Everything the forked child does before `exec`.
pub struct ChildSetup {
    pub parent: Pid,
    /// Always `None` on macOS.
    pub cgroup_procs: Option<std::ffi::CString>,
    pub data_limit: Option<u64>,
    /// Always `None` on macOS.
    pub nproc_limit: Option<u64>,
    /// Plugin end of the control socket, kept open across exec.
    pub control: std::os::fd::OwnedFd,
    /// Ignored on macOS (Seatbelt limits /dev).
    pub hide_dev: bool,
    /// (uid, gid) to switch to.
    pub ids: Option<(u32, u32)>,
    /// Ignored on macOS (Seatbelt denies the network).
    pub new_netns: bool,
    /// Always `None` on macOS.
    pub userns: Option<UserNs>,
    pub sandbox: super::sandbox::Prepared,
}

/// Linux user namespaces have no macOS counterpart.
#[derive(Debug, Clone)]
pub struct UserNs;

impl UserNs {
    pub fn probe() -> Option<Self> {
        None
    }

    pub fn current() -> Self {
        Self
    }
}

impl ChildSetup {
    #[allow(unsafe_code)]
    pub fn install(self, cmd: &mut Command) {
        // SAFETY: the closure runs between fork and exec, where only
        // async-signal-safe operations are allowed. It performs raw syscalls
        // only (setsid, setrlimit, fcntl, setgroups, setgid, setuid,
        // getppid) on integers prepared before the fork; it does not
        // allocate or take locks.
        unsafe {
            cmd.pre_exec(move || self.run());
        }
    }

    #[allow(unsafe_code)]
    fn run(&self) -> io::Result<()> {
        use rustix::process::{Resource, Rlimit};
        rustix::process::setsid()?;
        if let Some(bytes) = self.data_limit {
            rustix::process::setrlimit(
                Resource::Data,
                Rlimit {
                    current: Some(bytes),
                    maximum: Some(bytes),
                },
            )?;
        }
        rustix::io::fcntl_setfd(&self.control, rustix::io::FdFlags::empty())?;
        if let Some((uid, gid)) = self.ids {
            // SAFETY: plain libc calls with integer arguments; the child is
            // single-threaded.
            unsafe {
                if libc::setgroups(0, std::ptr::null()) != 0
                    || libc::setgid(gid) != 0
                    || libc::setuid(uid) != 0
                {
                    return Err(io::Error::last_os_error());
                }
            }
        }
        // No PDEATHSIG on macOS: at least do not start if the runtime is gone.
        if rustix::process::getppid() != Some(self.parent) {
            return Err(io::Error::other("runtime exited"));
        }
        self.sandbox.apply()
    }
}

/// No mount namespaces on macOS.
pub fn probe_mount_namespace() -> bool {
    false
}

/// No network namespaces on macOS.
pub fn probe_net_namespace() -> bool {
    false
}

// ---- leftover plugins of a runtime that was killed --------------------------
//
// Without PDEATHSIG a plugin outlives a runtime killed with SIGKILL. Each
// plugin's main pid and start time are recorded in its state folder; the
// next runtime stops that process group before starting the plugin again.
// The start time guards against a reused pid.

const PID_FILE: &str = "pid";

/// `(pgid, start seconds, start microseconds)` of a live process.
#[allow(unsafe_code)]
fn identity(pid: u32) -> Option<(u32, u64, u64)> {
    // SAFETY: all-zero is valid for this plain C struct; the kernel writes
    // at most the given size.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
    let n = unsafe {
        libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    (n == size).then_some((info.pbi_pgid, info.pbi_start_tvsec, info.pbi_start_tvusec))
}

/// Records a started plugin (its main pid leads its process group).
pub fn record_plugin(dir: &std::path::Path, g: &crate::platform::Group) {
    let raw = g.pid();
    if let Some((_, sec, usec)) = identity(raw) {
        let _ = std::fs::write(dir.join(PID_FILE), format!("{raw} {sec} {usec}\n"));
    }
}

/// Forgets a plugin that was stopped or reaped.
pub fn forget_plugin(dir: &std::path::Path) {
    let _ = std::fs::remove_file(dir.join(PID_FILE));
}

/// Stops the process group of a plugin left running by a previous runtime;
/// returns its pid.
pub fn stop_leftover(dir: &std::path::Path) -> Option<u32> {
    let text = std::fs::read_to_string(dir.join(PID_FILE)).ok()?;
    forget_plugin(dir);
    let mut it = text.split_whitespace().map(|v| v.parse::<u64>().ok());
    let (pid, sec, usec) = (it.next()??, it.next()??, it.next()??);
    let pid = u32::try_from(pid).ok()?;
    let (pgid, s, u) = identity(pid)?;
    if pgid != pid || s != sec || u != usec {
        return None; // pid reused by something else
    }
    let p = Pid::from_raw(pid as i32)?;
    rustix::process::kill_process_group(p, rustix::process::Signal::KILL).ok()?;
    Some(pid)
}

/// macOS: the control socket's file mode is the only check (no user
/// namespaces; plugins run as another user when the runtime is root).
pub fn peer_trusted(_sock: std::os::fd::BorrowedFd<'_>) -> bool {
    true
}

/// Polling fallback: exits are noticed at the next `fallback` tick.
pub struct Waker;

impl Waker {
    pub fn new() -> std::io::Result<Self> {
        Ok(Self)
    }

    pub fn wake(&self) {}

    pub fn wait(&self, _pids: &[u32], timeout: std::time::Duration, fallback: std::time::Duration) {
        std::thread::sleep(timeout.min(fallback));
    }
}
