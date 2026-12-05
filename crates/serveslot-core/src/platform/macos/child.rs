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
    /// Plugin end of the control socket, kept open across exec.
    pub control: std::os::fd::OwnedFd,
    /// Ignored on macOS (Seatbelt limits /dev).
    pub hide_dev: bool,
    /// (uid, gid) to switch to.
    pub ids: Option<(u32, u32)>,
    /// Ignored on macOS (Seatbelt denies the network).
    pub new_netns: bool,
    pub sandbox: super::sandbox::Prepared,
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
