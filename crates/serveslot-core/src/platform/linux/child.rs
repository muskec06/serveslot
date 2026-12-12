//! Linux: preparing a plugin process between fork and exec (session,
//! cgroup, rlimit, private /dev, network namespace, user switch,
//! PDEATHSIG, sandbox), probes for what this kernel allows, and process
//! housekeeping that reads `/proc`.

use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::process::Command;

use rustix::process::{Pid, Signal};

/// oom_score_adj of plugins: under system-wide memory pressure the kernel
/// kills a plugin (which is restarted) before the runtime or other programs.
pub const PLUGIN_OOM_SCORE_ADJ: &[u8] = b"500";
/// oom_score_adj the runtime asks for itself; lowering needs
/// CAP_SYS_RESOURCE, so without it the runtime keeps its inherited value.
const RUNTIME_OOM_SCORE_ADJ: &str = "-500";

pub fn protect_from_oom_killer() {
    let _ = fs::write("/proc/self/oom_score_adj", RUNTIME_OOM_SCORE_ADJ);
}

/// Orphans of plugins are re-parented to the runtime, so it can reap them.
pub fn become_subreaper() -> io::Result<()> {
    rustix::process::set_child_subreaper(Some(rustix::process::getpid()))?;
    Ok(())
}

/// A pipe whose ends are both close-on-exec (plugin stdout/stderr).
pub fn cloexec_pipe() -> io::Result<(std::os::fd::OwnedFd, std::os::fd::OwnedFd)> {
    Ok(rustix::pipe::pipe_with(rustix::pipe::PipeFlags::CLOEXEC)?)
}

/// Sets close-on-exec on every fd of this process above stderr. Fds the
/// runtime itself inherited without the flag (e.g. a parent's jobserver
/// pipe) would otherwise leak into every plugin. Our own fds already have it.
pub fn mark_inherited_cloexec() {
    let Ok(dir) = fs::read_dir("/proc/self/fd") else {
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
    pub cgroup_procs: Option<CString>,
    pub data_limit: Option<u64>,
    /// `RLIMIT_NPROC`, applied when switching to another user or entering
    /// a user namespace.
    pub nproc_limit: Option<u64>,
    /// Plugin end of the control socket, kept open across exec.
    pub control: std::os::fd::OwnedFd,
    pub hide_dev: bool,
    /// (uid, gid) to switch to.
    pub ids: Option<(u32, u32)>,
    pub new_netns: bool,
    /// Enter an unprivileged user namespace first (non-root runtime).
    pub userns: Option<UserNs>,
    /// Directories covered with an empty tmpfs in the plugin's mount
    /// namespace, with the paths under them it keeps (needs `hide_dev`).
    pub hide: Hidden,
    pub sandbox: super::sandbox::Prepared,
}

impl ChildSetup {
    #[allow(unsafe_code)]
    pub fn install(self, cmd: &mut Command) {
        let mut setup = self;
        // SAFETY: the closure runs between fork and exec, where only
        // async-signal-safe operations are allowed. It performs raw syscalls
        // only (setsid, unshare, mount, open_tree, move_mount, mkdir, symlink,
        // prctl, getppid, fcntl, open, write, close, close_range, setrlimit,
        // set*id, capset) on data prepared before the fork (C strings,
        // integers, `Hidden::trees` sized before the fork); it does not
        // allocate or take locks.
        unsafe {
            cmd.pre_exec(move || setup.run());
        }
    }

    fn run(&mut self) -> io::Result<()> {
        use rustix::process::{Resource, Rlimit};
        rustix::process::setsid()?;
        // Raising the score needs no privilege; ignore a missing /proc.
        if let Ok(fd) = rustix::fs::open(
            c"/proc/self/oom_score_adj",
            rustix::fs::OFlags::WRONLY | rustix::fs::OFlags::CLOEXEC,
            rustix::fs::Mode::empty(),
        ) {
            let _ = rustix::io::write(&fd, PLUGIN_OOM_SCORE_ADJ);
        }
        if let Some(procs) = &self.cgroup_procs {
            let fd = rustix::fs::open(
                procs.as_c_str(),
                rustix::fs::OFlags::WRONLY | rustix::fs::OFlags::CLOEXEC,
                rustix::fs::Mode::empty(),
            )?;
            rustix::io::write(&fd, b"0")?;
        }
        if let Some(bytes) = self.data_limit {
            rustix::process::setrlimit(
                Resource::Data,
                Rlimit {
                    current: Some(bytes),
                    maximum: Some(bytes),
                },
            )?;
        }
        if let Some(ns) = &self.userns {
            ns.enter()?;
        }
        if let Some(n) = self
            .nproc_limit
            .filter(|_| self.ids.is_some() || self.userns.is_some())
        {
            // Counted per user and user namespace (Linux 5.14+): with
            // `ids`, every plugin running as that user shares it; in its own
            // user namespace, the plugin's processes alone count.
            rustix::process::setrlimit(
                Resource::Nproc,
                Rlimit {
                    current: Some(n),
                    maximum: Some(n),
                },
            )?;
        }
        // Fds an embedding application opened without O_CLOEXEC after the
        // runtime's start-up sweep (or in another thread during the fork)
        // must not reach the plugin (faz-8/06d2 X9). Stdio is in place
        // already; the control fd is made inheritable below.
        close_range_cloexec();
        if self.hide_dev {
            private_dev()?;
            self.hide.apply()?;
        }
        if self.new_netns {
            // SAFETY: single-threaded child, as for the mount namespace.
            #[allow(unsafe_code)]
            unsafe {
                rustix::thread::unshare_unsafe(rustix::thread::UnshareFlags::NEWNET)?
            };
        }
        rustix::io::fcntl_setfd(&self.control, rustix::io::FdFlags::empty())?;
        if let Some((uid, gid)) = self.ids {
            // In the forked child there is a single thread, so the
            // thread-level calls change the whole process.
            rustix::thread::set_thread_groups(&[])?;
            rustix::thread::set_thread_gid(rustix::process::Gid::from_raw(gid))?;
            rustix::thread::set_thread_uid(rustix::process::Uid::from_raw(uid))?;
        }
        // Still root (a root runtime with `RunAs::Same`): give up every
        // capability, for good (faz-8/06d1 X2).
        if rustix::process::geteuid().is_root() {
            drop_root_capabilities()?;
        }
        // After the uid change: changing credentials clears PDEATHSIG.
        rustix::process::set_parent_process_death_signal(Some(Signal::KILL))?;
        // The runtime may have died before PDEATHSIG was armed.
        if rustix::process::getppid() != Some(self.parent) {
            return Err(io::Error::other("runtime exited"));
        }
        // Last: the seccomp filter forbids several of the calls above.
        self.sandbox.apply()
    }
}

/// Runs in the forked child of a root runtime whose plugin stays root:
/// empties the capability bounding set, locks root out of gaining
/// capabilities on exec (`SECBIT_NOROOT`), then drops every capability.
/// The plugin keeps uid 0 (and so owner access to root's files) but no
/// privilege beyond that: no mknod of devices, no raw I/O, no mounts.
#[allow(unsafe_code)]
fn drop_root_capabilities() -> io::Result<()> {
    use rustix::thread::{CapabilitiesSecureBits as Bits, CapabilitySet, CapabilitySets};
    for cap in 0..64 {
        // SAFETY: prctl with integer arguments only. EINVAL past the
        // kernel's last capability ends the loop.
        if unsafe { libc::prctl(libc::PR_CAPBSET_DROP, cap, 0, 0, 0) } != 0 {
            let e = io::Error::last_os_error();
            if e.raw_os_error() == Some(libc::EINVAL) {
                break;
            }
            return Err(e);
        }
    }
    rustix::thread::set_capabilities_secure_bits(
        Bits::NO_ROOT | Bits::NO_ROOT_LOCKED | Bits::NO_SETUID_FIXUP | Bits::NO_SETUID_FIXUP_LOCKED,
    )?;
    rustix::thread::clear_ambient_capability_set()?;
    rustix::thread::set_capabilities(
        None,
        CapabilitySets {
            effective: CapabilitySet::empty(),
            permitted: CapabilitySet::empty(),
            inheritable: CapabilitySet::empty(),
        },
    )?;
    Ok(())
}

/// Marks every fd above stderr close-on-exec (Linux 5.11+; older kernels
/// rely on the runtime's start-up sweep).
#[allow(unsafe_code)]
fn close_range_cloexec() {
    const CLOSE_RANGE_CLOEXEC: libc::c_uint = 1 << 2;
    // SAFETY: close_range with integer arguments only.
    unsafe {
        libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, CLOSE_RANGE_CLOEXEC);
    }
}

/// One path kept visible under a hidden directory.
#[derive(Debug)]
pub struct Keep {
    pub path: CString,
    /// Directories to create on the tmpfs first (outermost first).
    pub parents: Vec<CString>,
    pub is_dir: bool,
}

/// One directory covered with an empty tmpfs.
#[derive(Debug)]
pub struct HiddenDir {
    pub root: CString,
    pub keep: Vec<Keep>,
}

/// Directories hidden from a plugin without `needs.net` (faz-8/06d2 X1):
/// the Unix sockets of other programs (`/run/user/<uid>/bus`, the system
/// bus, resolved, nscd, X11) live there, and connecting to a socket by
/// path is not covered by Landlock. The plugin's own folders and the
/// paths its manifest declares are bind-mounted back.
#[derive(Debug, Default)]
pub struct Hidden {
    pub dirs: Vec<HiddenDir>,
    /// One slot per kept path, filled between fork and exec (allocated
    /// before the fork).
    pub trees: Vec<Option<std::os::fd::OwnedFd>>,
}

impl Hidden {
    /// Sizes `trees` for every kept path; call before the fork.
    pub fn new(dirs: Vec<HiddenDir>) -> Self {
        let n = dirs.iter().map(|d| d.keep.len()).max().unwrap_or(0);
        let mut trees = Vec::with_capacity(n);
        trees.resize_with(n, || None);
        Self { dirs, trees }
    }

    /// In the child, inside its own mount namespace. Allocation-free.
    fn apply(&mut self) -> io::Result<()> {
        use rustix::fs::{Mode, OFlags, CWD};
        use rustix::mount::*;
        for dir in &self.dirs {
            for (slot, k) in self.trees.iter_mut().zip(&dir.keep) {
                *slot = match open_tree(
                    CWD,
                    k.path.as_c_str(),
                    OpenTreeFlags::OPEN_TREE_CLONE
                        | OpenTreeFlags::OPEN_TREE_CLOEXEC
                        | OpenTreeFlags::AT_RECURSIVE,
                ) {
                    Ok(t) => Some(t),
                    Err(rustix::io::Errno::NOENT) => None,
                    Err(e) => return Err(e.into()),
                };
            }
            mount(
                c"tmpfs",
                dir.root.as_c_str(),
                c"tmpfs",
                MountFlags::NOSUID | MountFlags::NODEV | MountFlags::NOEXEC,
                c"mode=755,size=64k",
            )?;
            for (slot, k) in self.trees.iter_mut().zip(&dir.keep) {
                let Some(tree) = slot.take() else { continue };
                for p in &k.parents {
                    match rustix::fs::mkdir(p.as_c_str(), Mode::from_raw_mode(0o755)) {
                        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                        Err(e) => return Err(e.into()),
                    }
                }
                if k.is_dir {
                    match rustix::fs::mkdir(k.path.as_c_str(), Mode::from_raw_mode(0o755)) {
                        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
                        Err(e) => return Err(e.into()),
                    }
                } else {
                    drop(rustix::fs::open(
                        k.path.as_c_str(),
                        OFlags::CREATE | OFlags::WRONLY | OFlags::CLOEXEC,
                        Mode::from_raw_mode(0o644),
                    )?);
                }
                move_mount(
                    &tree,
                    c"",
                    CWD,
                    k.path.as_c_str(),
                    MoveMountFlags::MOVE_MOUNT_F_EMPTY_PATH,
                )?;
            }
        }
        Ok(())
    }
}

/// Device nodes every program may expect; everything else in /dev is gone.
const KEEP_DEV: [&std::ffi::CStr; 5] = [
    c"/dev/null",
    c"/dev/zero",
    c"/dev/full",
    c"/dev/random",
    c"/dev/urandom",
];

/// Runs in the forked child: new mount namespace with a tmpfs over /dev
/// holding only [`KEEP_DEV`], /dev/shm and the /dev/fd links.
#[allow(unsafe_code)]
pub fn private_dev() -> io::Result<()> {
    use rustix::fs::{Mode, OFlags, CWD};
    use rustix::mount::*;
    // SAFETY: the child is single-threaded, so unsharing the mount namespace
    // cannot surprise another thread.
    unsafe { rustix::thread::unshare_unsafe(rustix::thread::UnshareFlags::NEWNS)? };
    mount_change(
        c"/",
        MountPropagationFlags::REC | MountPropagationFlags::PRIVATE,
    )?;
    let mut keep: [Option<std::os::fd::OwnedFd>; 5] = [None, None, None, None, None];
    for (slot, path) in keep.iter_mut().zip(KEEP_DEV) {
        *slot = open_tree(
            CWD,
            path,
            OpenTreeFlags::OPEN_TREE_CLONE | OpenTreeFlags::OPEN_TREE_CLOEXEC,
        )
        .ok();
    }
    mount(
        c"tmpfs",
        c"/dev",
        c"tmpfs",
        MountFlags::NOSUID | MountFlags::NOEXEC,
        c"mode=755,size=64k",
    )?;
    for (tree, path) in keep.iter().zip(KEEP_DEV) {
        if let Some(tree) = tree {
            drop(rustix::fs::open(
                path,
                OFlags::CREATE | OFlags::WRONLY | OFlags::CLOEXEC,
                Mode::from_raw_mode(0o666),
            )?);
            move_mount(
                tree,
                c"",
                CWD,
                path,
                MoveMountFlags::MOVE_MOUNT_F_EMPTY_PATH,
            )?;
        }
    }
    rustix::fs::mkdir(c"/dev/shm", Mode::from_raw_mode(0o1777))?;
    mount(
        c"tmpfs",
        c"/dev/shm",
        c"tmpfs",
        MountFlags::NOSUID | MountFlags::NODEV,
        c"mode=1777,size=16m",
    )?;
    for (target, link) in [
        (c"/proc/self/fd", c"/dev/fd"),
        (c"/proc/self/fd/0", c"/dev/stdin"),
        (c"/proc/self/fd/1", c"/dev/stdout"),
        (c"/proc/self/fd/2", c"/dev/stderr"),
    ] {
        rustix::fs::symlink(target, link)?;
    }
    Ok(())
}

/// An unprivileged user namespace that maps the plugin's uid and gid to
/// themselves. Inside it the forked child may create mount and network
/// namespaces without root; `exec` then drops the namespace's capabilities
/// because the plugin's uid there is not 0.
#[derive(Debug, Clone)]
pub struct UserNs {
    uid_map: Vec<u8>,
    gid_map: Vec<u8>,
}

impl UserNs {
    /// Maps for the calling process's ids; built before the fork.
    pub fn current() -> Self {
        let uid = rustix::process::geteuid().as_raw();
        let gid = rustix::process::getegid().as_raw();
        Self {
            uid_map: format!("{uid} {uid} 1\n").into_bytes(),
            gid_map: format!("{gid} {gid} 1\n").into_bytes(),
        }
    }

    /// Runs in the forked child: only raw syscalls on prepared buffers.
    #[allow(unsafe_code)]
    fn enter(&self) -> io::Result<()> {
        // SAFETY: the child is single-threaded (unshare of a user namespace
        // fails in a multi-threaded process anyway).
        unsafe { rustix::thread::unshare_unsafe(rustix::thread::UnshareFlags::NEWUSER)? };
        // Unprivileged gid maps need setgroups denied first.
        write_file(c"/proc/self/setgroups", b"deny")?;
        write_file(c"/proc/self/uid_map", &self.uid_map)?;
        write_file(c"/proc/self/gid_map", &self.gid_map)
    }

    /// Can a child enter a user namespace and, inside it, get a private
    /// /dev and an empty network namespace? (Fails where unprivileged user
    /// namespaces are off or restricted, e.g. by AppArmor.)
    #[allow(unsafe_code)]
    pub fn probe() -> Option<Self> {
        const SUPPORTED: i32 = 125;
        let ns = Self::current();
        let inner = ns.clone();
        let mut cmd = Command::new("/");
        // SAFETY: same constraints as `ChildSetup::install`.
        unsafe {
            cmd.pre_exec(move || {
                inner.enter()?;
                private_dev()?;
                rustix::thread::unshare_unsafe(rustix::thread::UnshareFlags::NEWNET)?;
                Err(io::Error::from_raw_os_error(SUPPORTED))
            });
        }
        matches!(cmd.spawn(), Err(e) if e.raw_os_error() == Some(SUPPORTED)).then_some(ns)
    }
}

fn write_file(path: &std::ffi::CStr, data: &[u8]) -> io::Result<()> {
    let fd = rustix::fs::open(
        path,
        rustix::fs::OFlags::WRONLY | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    )?;
    rustix::io::write(&fd, data)?;
    Ok(())
}

/// Can this process give children an empty network namespace?
#[allow(unsafe_code)]
pub fn probe_net_namespace() -> bool {
    const SUPPORTED: i32 = 125;
    let mut cmd = Command::new("/");
    // SAFETY: same constraints as `ChildSetup::install`; one raw syscall.
    unsafe {
        cmd.pre_exec(|| {
            rustix::thread::unshare_unsafe(rustix::thread::UnshareFlags::NEWNET)?;
            Err(io::Error::from_raw_os_error(SUPPORTED))
        });
    }
    matches!(cmd.spawn(), Err(e) if e.raw_os_error() == Some(SUPPORTED))
}

/// Can this process give children a private /dev? Forks a child that tries
/// and reports back without exec'ing anything.
#[allow(unsafe_code)]
pub fn probe_mount_namespace() -> bool {
    const SUPPORTED: i32 = 125; // ECANCELED: "worked, stop before exec"
    let mut cmd = Command::new("/");
    // SAFETY: same constraints as `ChildSetup::install`; only raw syscalls.
    unsafe {
        cmd.pre_exec(|| {
            private_dev()?;
            Err(io::Error::from_raw_os_error(SUPPORTED))
        });
    }
    matches!(cmd.spawn(), Err(e) if e.raw_os_error() == Some(SUPPORTED))
}

/// PDEATHSIG stops plugins with the runtime on Linux: nothing to record.
pub fn record_plugin(_dir: &std::path::Path, _g: &crate::platform::Group) {}

pub fn forget_plugin(_dir: &std::path::Path) {}

pub fn stop_leftover(_dir: &std::path::Path) -> Option<u32> {
    None
}

/// May the peer of this Unix socket use the runtime's control socket?
/// Root may; otherwise the peer must share our user namespace. Plugins of
/// a non-root runtime run as the same uid but in their own user namespace
/// ([`UserNs`]), so file modes alone would let them in.
pub fn peer_trusted(sock: std::os::fd::BorrowedFd<'_>) -> bool {
    let Ok(cred) = rustix::net::sockopt::socket_peercred(sock) else {
        return false;
    };
    if cred.uid.is_root() {
        return true;
    }
    let Ok(me) = std::fs::read_link("/proc/self/ns/user") else {
        // No /proc: nothing to compare (and no user namespaces in use).
        return true;
    };
    let pid = cred.pid.as_raw_nonzero();
    std::fs::read_link(format!("/proc/{pid}/ns/user")).is_ok_and(|peer| peer == me)
}

/// Lets a loop sleep until a plugin process exits, someone calls
/// [`wake`](Self::wake), or a timeout passes (faz-6/05: the embedded host
/// thread need not poll). Exits are seen through pidfds (Linux 5.3+); with
/// none, the wait is capped at `fallback`.
pub struct Waker {
    read: std::os::unix::net::UnixStream,
    write: std::os::unix::net::UnixStream,
}

impl Waker {
    pub fn new() -> io::Result<Self> {
        let (read, write) = std::os::unix::net::UnixStream::pair()?;
        read.set_nonblocking(true)?;
        write.set_nonblocking(true)?;
        Ok(Self { read, write })
    }

    /// Ends the current or next [`wait`](Self::wait) early.
    pub fn wake(&self) {
        let _ = io::Write::write(&mut &self.write, &[1]);
    }

    /// Waits up to `timeout` for an exit of one of `pids` (unreaped
    /// children: their pidfd stays readable until reaped) or a wake-up.
    #[allow(unsafe_code)]
    pub fn wait(&self, pids: &[u32], timeout: std::time::Duration, fallback: std::time::Duration) {
        use std::os::fd::AsRawFd;
        let mut timeout = timeout;
        let mut owned = Vec::with_capacity(pids.len());
        for &p in pids {
            match Pid::from_raw(p as i32)
                .map(|pid| rustix::process::pidfd_open(pid, rustix::process::PidfdFlags::empty()))
            {
                Some(Ok(fd)) => owned.push(fd),
                // Gone already, or no pidfd: do not sleep past an exit.
                _ => timeout = timeout.min(fallback),
            }
        }
        let mut fds: Vec<libc::pollfd> = std::iter::once(self.read.as_raw_fd())
            .chain(owned.iter().map(|f| f.as_raw_fd()))
            .map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            })
            .collect();
        let ms = timeout.as_millis().min(i32::MAX as u128) as libc::c_int;
        // SAFETY: `fds` is a valid, initialized pollfd array of the given
        // length; the descriptors stay open for the call.
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, ms) };
        let mut sink = [0u8; 64];
        while io::Read::read(&mut &self.read, &mut sink).is_ok_and(|n| n > 0) {}
    }
}
