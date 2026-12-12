//! Restrictions applied to every plugin right before `exec`:
//!
//! - **Landlock** (files): read/execute under the system directories, the
//!   plugin's own folder and executable and `needs.read`; full access only
//!   in its work dir and `needs.write`. On ABI 4+ TCP bind/connect is also
//!   denied unless `net = "open"`/`"local"`; on ABI 6+ signals to processes
//!   outside the plugin are blocked.
//! - **seccomp** (system calls): a deny list of calls a plugin never needs
//!   (mounts, namespaces, module loading, ptrace, bpf, io_uring, clock
//!   setting, ...) answering EPERM; with `net = "none"` also IPv4/IPv6 and
//!   packet sockets. Everything else is allowed.
//! - `no_new_privs`, so set-uid programs cannot regain privileges.
//!
//! Everything is prepared in the runtime (ruleset fd, BPF program); the
//! forked child only issues three system calls ([`Prepared::apply`]).

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};

/// What the kernel offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Support {
    /// Landlock ABI version, 0 = unavailable.
    pub landlock_abi: u32,
    pub seccomp: bool,
}

impl Support {
    /// The first missing feature, if any (a `strict` plugin will not start).
    pub fn missing(self) -> Option<&'static str> {
        if self.landlock_abi == 0 {
            Some("Landlock")
        } else if !self.seccomp {
            Some("seccomp")
        } else {
            None
        }
    }

    /// Are files outside the declared paths refused?
    pub fn files(self) -> bool {
        self.landlock_abi > 0
    }

    /// Is undeclared network access refused?
    pub fn net(self) -> bool {
        self.seccomp
    }

    /// Are dangerous system calls (mount, chroot, ptrace, ...) refused?
    pub fn syscalls(self) -> bool {
        self.seccomp
    }

    /// Startup warnings when the sandbox is enabled but incomplete.
    pub fn warnings(self) -> Vec<String> {
        let mut w = Vec::new();
        if self.landlock_abi == 0 {
            w.push("Landlock unavailable: plugins can read and write any file their user can (strict plugins will not start)".into());
        }
        if !self.seccomp {
            w.push(
                "seccomp unavailable: no system call filter (strict plugins will not start)".into(),
            );
        }
        w
    }

    /// JSON object members for `serveslotd features`.
    pub fn json_fields(self) -> String {
        format!(
            "\"landlock_abi\": {}, \"seccomp\": {}",
            self.landlock_abi, self.seccomp
        )
    }
}

/// One plugin's file and network allowances.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// `<plugin>:<work folder>`: names the plugin's sandbox profile where
    /// the system has one (Windows AppContainer); unused here.
    pub name: String,
    /// Directories that may only be listed (no file in them opened).
    pub list: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    /// Allow creating IPv4/IPv6 sockets and TCP bind/connect.
    pub net: bool,
}

/// System locations every program may read and execute from.
pub const SYSTEM_READ: [&str; 9] = [
    "/usr", "/lib", "/lib64", "/lib32", "/bin", "/sbin", "/etc", "/opt", "/proc",
];

/// Device nodes a plugin may read and write by path (see also `private_dev`).
pub const DEV_RW: [&str; 6] = [
    "/dev/null",
    "/dev/zero",
    "/dev/full",
    "/dev/random",
    "/dev/urandom",
    "/dev/shm",
];

// ---- Landlock ----------------------------------------------------------

const LL_CREATE_RULESET_VERSION: u32 = 1;
const LL_RULE_PATH_BENEATH: libc::c_int = 1;

const FS_EXECUTE: u64 = 1 << 0;
const FS_WRITE_FILE: u64 = 1 << 1;
const FS_READ_FILE: u64 = 1 << 2;
const FS_READ_DIR: u64 = 1 << 3;
const FS_V1_ALL: u64 = (1 << 13) - 1;
const FS_REFER: u64 = 1 << 13;
const FS_TRUNCATE: u64 = 1 << 14;
/// Rights that apply to regular files (others are for directories only).
const FS_FILE_RIGHTS: u64 = FS_EXECUTE | FS_WRITE_FILE | FS_READ_FILE | FS_TRUNCATE;
const NET_BIND_TCP: u64 = 1;
const NET_CONNECT_TCP: u64 = 2;
const SCOPE_ABSTRACT_UNIX: u64 = 1;
const SCOPE_SIGNAL: u64 = 2;

#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
    scoped: u64,
}

#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

#[allow(unsafe_code)]
fn landlock_abi() -> u32 {
    // SAFETY: with the VERSION flag the kernel reads no memory (null attr,
    // size 0) and only returns an integer.
    let r = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<RulesetAttr>(),
            0usize,
            LL_CREATE_RULESET_VERSION,
        )
    };
    u32::try_from(r).unwrap_or(0)
}

fn handled_fs(abi: u32) -> u64 {
    // IOCTL_DEV (ABI 5) is left unhandled: device fds are opened by the
    // runtime anyway, and ioctls on /dev/null and friends stay harmless.
    let mut fs = FS_V1_ALL;
    if abi >= 2 {
        fs |= FS_REFER;
    }
    if abi >= 3 {
        fs |= FS_TRUNCATE;
    }
    fs
}

/// Builds a Landlock ruleset fd for `rules` (in the runtime, not the child).
#[allow(unsafe_code)]
pub fn landlock_ruleset(abi: u32, rules: &Rules) -> io::Result<OwnedFd> {
    let fs = handled_fs(abi);
    HANDLED_FS.store(fs, std::sync::atomic::Ordering::Relaxed);
    let attr = RulesetAttr {
        handled_access_fs: fs,
        handled_access_net: if abi >= 4 && !rules.net {
            NET_BIND_TCP | NET_CONNECT_TCP
        } else {
            0
        },
        scoped: if abi >= 6 {
            SCOPE_ABSTRACT_UNIX | SCOPE_SIGNAL
        } else {
            0
        },
    };
    let size = match abi {
        0..=3 => 8,
        4 | 5 => 16,
        _ => 24,
    };
    // SAFETY: `attr` is a live repr(C) struct of at least `size` bytes.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            &attr as *const RulesetAttr,
            size as libc::size_t,
            0u32,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the kernel just returned this fd to us; nothing else owns it.
    let ruleset = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    let read = FS_EXECUTE | FS_READ_FILE | FS_READ_DIR;
    for (paths, access) in [
        (&rules.list, FS_READ_DIR),
        (&rules.read, read),
        (&rules.write, fs),
    ] {
        for p in paths {
            add_path(&ruleset, p, access)?;
        }
    }
    Ok(ruleset)
}

/// Paths whose rules are (re)added in the child, after its private /dev
/// exists: a tmpfs mounted there is a different inode than the runtime's.
const CHILD_RULES: [(&std::ffi::CStr, u64); 2] = [(c"/dev", FS_READ_DIR), (c"/dev/shm", u64::MAX)];

fn add_path(ruleset: &OwnedFd, path: &Path, access: u64) -> io::Result<()> {
    add_path_raw(ruleset, path, access)
        .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))
}

/// Allocation-free (usable between fork and exec). `access` is clipped to
/// what the ruleset handles and, for files, to file rights.
#[allow(unsafe_code)]
fn add_path_raw<P: rustix::path::Arg>(ruleset: &OwnedFd, path: P, access: u64) -> io::Result<()> {
    let target = match rustix::fs::open(
        path,
        rustix::fs::OFlags::PATH | rustix::fs::OFlags::CLOEXEC,
        rustix::fs::Mode::empty(),
    ) {
        Ok(fd) => fd,
        // Not on this system (e.g. /lib64 on ARM): nothing to allow.
        Err(rustix::io::Errno::NOENT) => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let is_dir = rustix::fs::fstat(&target)
        .map(|st| {
            rustix::fs::FileType::from_raw_mode(st.st_mode) == rustix::fs::FileType::Directory
        })
        .unwrap_or(false);
    let access = access & HANDLED_FS.load(std::sync::atomic::Ordering::Relaxed);
    let attr = PathBeneathAttr {
        allowed_access: if is_dir {
            access
        } else {
            access & FS_FILE_RIGHTS
        },
        parent_fd: target.as_raw_fd(),
    };
    // SAFETY: `attr` is a live packed struct as the kernel ABI requires; both
    // fds are open for the duration of the call.
    let r = unsafe {
        libc::syscall(
            libc::SYS_landlock_add_rule,
            ruleset.as_raw_fd(),
            LL_RULE_PATH_BENEATH,
            &attr as *const PathBeneathAttr,
            0u32,
        )
    };
    if r < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Rights the rulesets of this process handle (set by `landlock_ruleset`).
static HANDLED_FS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

// ---- seccomp -------------------------------------------------------------

#[path = "sandbox_tables.rs"]
mod tables;
use tables::{Abi, ABIS};

#[cfg(target_arch = "x86_64")]
const NATIVE: &str = "x86_64";
#[cfg(target_arch = "x86")]
const NATIVE: &str = "i386";
#[cfg(target_arch = "aarch64")]
const NATIVE: &str = "aarch64";
#[cfg(target_arch = "arm")]
const NATIVE: &str = "arm";

const RET_ALLOW: u32 = 0x7fff_0000;
const RET_ERRNO: u32 = 0x0005_0000;

/// One classic-BPF instruction (`struct sock_filter`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Insn {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

const LD_W_ABS: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
const JEQ_K: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
const JSET_K: u16 = 0x45; // BPF_JMP | BPF_JSET | BPF_K
const RET_K: u16 = 0x06; // BPF_RET | BPF_K
const JA: u16 = 0x05; // BPF_JMP | BPF_JA (32-bit offset in k)

fn stmt(code: u16, k: u32) -> Insn {
    Insn {
        code,
        jt: 0,
        jf: 0,
        k,
    }
}

fn jump(code: u16, k: u32, jt: u8, jf: u8) -> Insn {
    Insn { code, jt, jf, k }
}

const OFF_NR: u32 = 0;
const OFF_ARCH: u32 = 4;
/// Low 32 bits of the first argument (all supported targets are little-endian).
const OFF_ARG0: u32 = 16;
const OFF_ARG1: u32 = 24;
const OFF_ARG2: u32 = 32;
/// Set in S_IFCHR and S_IFBLK, clear in regular files, FIFOs and sockets.
const S_IFCHR_BIT: u32 = 0o020000;

/// Namespace flags a plugin may not pass to clone().
const CLONE_NS_FLAGS: u32 = (libc::CLONE_NEWNS
    | libc::CLONE_NEWUTS
    | libc::CLONE_NEWIPC
    | libc::CLONE_NEWUSER
    | libc::CLONE_NEWPID
    | libc::CLONE_NEWNET
    | libc::CLONE_NEWCGROUP) as u32;

/// The seccomp program for one plugin.
///
/// A plugin may be of any ABI the kernel runs (an i386 program under an
/// x86_64 runtime, an arm one on an aarch64 kernel), so the program
/// dispatches on the arch value to one section per known ABI, each with that
/// ABI's numbers. An unknown arch gets EPERM for every call: a deny list
/// with another ABI's numbers would let its calls through.
/// `protect`: pids and process groups (as `kill` takes them: positive and
/// negated) no signal may reach, the runtime's own (faz-8/06d3).
pub fn seccomp_filter(allow_net: bool, protect: &[u32]) -> Vec<Insn> {
    let mut abis: Vec<&Abi> = ABIS.iter().collect();
    abis.sort_by_key(|a| a.name != NATIVE); // native first: one compare
    let sections: Vec<Vec<Insn>> = abis
        .iter()
        .map(|a| section(a, allow_net, protect))
        .collect();
    let mut p = vec![stmt(LD_W_ABS, OFF_ARCH)];
    // Dispatch: 2 insns per ABI, then the unknown-arch return.
    let head = 1 + 2 * abis.len() + 1;
    let mut start = head;
    for (i, a) in abis.iter().enumerate() {
        p.push(jump(JEQ_K, a.audit_arch, 0, 1));
        let here = 1 + 2 * i + 2; // index after the JA
        p.push(stmt(JA, (start - here) as u32));
        start += sections[i].len();
    }
    p.push(stmt(RET_K, RET_ERRNO | libc::EPERM as u32));
    for s in sections {
        p.extend(s);
    }
    p
}

/// The checks for one ABI; ends with its own return.
fn section(abi: &Abi, allow_net: bool, protect: &[u32]) -> Vec<Insn> {
    let eperm = RET_ERRNO | libc::EPERM as u32;
    let enosys = RET_ERRNO | libc::ENOSYS as u32;
    let mut p = vec![stmt(LD_W_ABS, OFF_NR)];
    if abi.x32_bit {
        // x32 system calls share the arch value; refuse them.
        p.push(jump(JSET_K, 0x4000_0000, 0, 1));
        p.push(stmt(RET_K, eperm));
    }
    for &nr in abi.denied {
        p.push(jump(JEQ_K, nr, 0, 1));
        p.push(stmt(RET_K, eperm));
    }
    // clone3 passes flags in memory BPF cannot read: make libc fall back
    // to clone, whose flags we check.
    p.push(jump(JEQ_K, abi.clone3, 0, 1));
    p.push(stmt(RET_K, enosys));
    p.push(jump(JEQ_K, abi.clone, 0, 3));
    p.push(stmt(LD_W_ABS, OFF_ARG0));
    p.push(jump(JSET_K, CLONE_NS_FLAGS, 0, 1));
    p.push(stmt(RET_K, eperm));
    // Signals (and pidfds) aimed at the runtime: its pid or group.
    for &nr in abi.signal_pid {
        let n = protect.len();
        if n == 0 || n > 64 {
            break;
        }
        p.push(stmt(LD_W_ABS, OFF_NR));
        // Not this call: skip the arg load, the compares, JA and RET.
        p.push(jump(JEQ_K, nr, 0, (n + 3) as u8));
        p.push(stmt(LD_W_ABS, OFF_ARG0));
        for (i, &pid) in protect.iter().enumerate() {
            // A match jumps over the remaining compares and the JA.
            p.push(jump(JEQ_K, pid, (n - i) as u8, 0));
        }
        p.push(stmt(JA, 1));
        p.push(stmt(RET_K, eperm));
    }
    // Device nodes (mknod S_IFCHR/S_IFBLK); FIFOs and sockets stay allowed
    // (faz-8/06d1 X2: a root plugin without capabilities fails anyway).
    for (nr, mode_arg) in [(abi.mknod, OFF_ARG1), (Some(abi.mknodat), OFF_ARG2)] {
        let Some(nr) = nr else { continue };
        p.push(stmt(LD_W_ABS, OFF_NR));
        p.push(jump(JEQ_K, nr, 0, 3));
        p.push(stmt(LD_W_ABS, mode_arg));
        p.push(jump(JSET_K, S_IFCHR_BIT, 0, 1));
        p.push(stmt(RET_K, eperm));
    }
    if !allow_net {
        // Only local sockets without `needs.net` (faz-8/06d1 X7): Unix
        // sockets, and netlink, which sees the plugin's own (empty)
        // network namespace. Every other family (inet, packet, SMC, RDS,
        // vsock, ...) is refused.
        p.push(stmt(LD_W_ABS, OFF_NR));
        p.push(jump(JEQ_K, abi.socket, 0, 4));
        p.push(stmt(LD_W_ABS, OFF_ARG0));
        p.push(jump(JEQ_K, libc::AF_UNIX as u32, 2, 0));
        p.push(jump(JEQ_K, libc::AF_NETLINK as u32, 1, 0));
        p.push(stmt(RET_K, eperm));
        // socketcall(SYS_SOCKET, args*) hides the domain from BPF: refuse
        // socket creation that way (Unix sockets included; the control
        // socket is inherited).
        if let Some(sc) = abi.socketcall {
            p.push(stmt(LD_W_ABS, OFF_NR));
            p.push(jump(JEQ_K, sc, 0, 3));
            p.push(stmt(LD_W_ABS, OFF_ARG0));
            p.push(jump(JEQ_K, 1, 0, 1)); // SYS_SOCKET
            p.push(stmt(RET_K, eperm));
        }
    }
    p.push(stmt(RET_K, RET_ALLOW));
    p
}

// ---- probing and applying --------------------------------------------------

/// Everything a child applies before exec, built in the runtime.
#[derive(Debug, Default)]
pub struct Prepared {
    pub ruleset: Option<OwnedFd>,
    pub filter: Option<Vec<Insn>>,
}

impl Prepared {
    /// The command that starts `exec` (on Linux the executable itself; the
    /// restrictions are applied in the forked child by [`Prepared::apply`]).
    pub fn command(&self, exec: &Path) -> std::process::Command {
        std::process::Command::new(exec)
    }

    pub fn build(support: Support, rules: &Rules) -> io::Result<Self> {
        Ok(Self {
            ruleset: if support.landlock_abi > 0 {
                Some(landlock_ruleset(support.landlock_abi, rules)?)
            } else {
                None
            },
            filter: support
                .seccomp
                .then(|| seccomp_filter(rules.net, &runtime_ids())),
        })
    }

    /// In the forked child: no_new_privs, Landlock, seccomp (in that order;
    /// the filter would otherwise have to allow the Landlock calls).
    #[allow(unsafe_code)]
    pub fn apply(&self) -> io::Result<()> {
        // SAFETY: plain prctl/syscall invocations with integer arguments or
        // pointers to data owned by `self`, valid for the call. No allocation.
        unsafe {
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
                return Err(io::Error::last_os_error());
            }
            if let Some(rs) = &self.ruleset {
                for (path, access) in CHILD_RULES {
                    add_path_raw(rs, path, access)?;
                }
                if libc::syscall(libc::SYS_landlock_restrict_self, rs.as_raw_fd(), 0u32) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            if let Some(f) = &self.filter {
                let prog = libc::sock_fprog {
                    len: f.len() as u16,
                    filter: f.as_ptr() as *mut libc::sock_filter,
                };
                if libc::prctl(
                    libc::PR_SET_SECCOMP,
                    libc::SECCOMP_MODE_FILTER,
                    &prog as *const libc::sock_fprog,
                    0,
                    0,
                ) != 0
                {
                    return Err(io::Error::last_os_error());
                }
            }
        }
        Ok(())
    }
}

/// The runtime's pid and process group, positive and negated (`kill`'s
/// group form), for [`seccomp_filter`]'s `protect`.
pub fn runtime_ids() -> Vec<u32> {
    let pid = rustix::process::getpid().as_raw_nonzero().get();
    let pgid = rustix::process::getpgrp().as_raw_nonzero().get();
    let mut ids = vec![
        pid as u32,
        pid.wrapping_neg() as u32,
        pgid as u32,
        pgid.wrapping_neg() as u32,
    ];
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Finds out what this kernel (or emulator) supports by applying a
/// harmless sandbox in a throwaway child.
#[allow(unsafe_code)]
pub fn probe() -> Support {
    const OK: i32 = 125; // ECANCELED: "worked, stop before exec"
    let abi = landlock_abi();
    let try_it = |prepared: Prepared| {
        let mut cmd = std::process::Command::new("/");
        // SAFETY: the closure only performs the syscalls in `apply`.
        unsafe {
            std::os::unix::process::CommandExt::pre_exec(&mut cmd, move || {
                prepared.apply()?;
                Err(io::Error::from_raw_os_error(OK))
            });
        }
        matches!(cmd.spawn(), Err(e) if e.raw_os_error() == Some(OK))
    };
    let seccomp = try_it(Prepared {
        ruleset: None,
        filter: Some(seccomp_filter(true, &[])),
    });
    let landlock_abi = if abi > 0 {
        let rules = Rules {
            list: vec![],
            read: vec!["/".into()],
            write: vec![],
            net: true,
            ..Rules::default()
        };
        let works = landlock_ruleset(abi, &rules).is_ok_and(|rs| {
            try_it(Prepared {
                ruleset: Some(rs),
                filter: None,
            })
        });
        if works {
            abi
        } else {
            0
        }
    } else {
        0
    };
    Support {
        landlock_abi,
        seccomp,
    }
}

/// A removed plugin's sandbox leaves nothing behind here (the Windows
/// sandbox deletes its AppContainer profile and ACL entries).
pub fn forget(_rules: &Rules) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_jumps_stay_inside_the_program() {
        for net in [false, true] {
            let p = seccomp_filter(net, &[4242]);
            for (i, insn) in p.iter().enumerate() {
                if insn.code == JA {
                    assert!(i + 1 + (insn.k as usize) < p.len());
                } else if insn.code & 0x07 == 0x05 {
                    assert!(i + 1 + (insn.jt.max(insn.jf) as usize) < p.len());
                }
            }
            assert_eq!(p.last().unwrap(), &stmt(RET_K, RET_ALLOW));
            assert!(p.len() < 4096);
        }
    }

    #[test]
    fn strict_needs_both_features() {
        let full = Support {
            landlock_abi: 1,
            seccomp: true,
        };
        assert_eq!(full.missing(), None);
        assert_eq!(
            Support {
                landlock_abi: 0,
                ..full
            }
            .missing(),
            Some("Landlock")
        );
        assert_eq!(
            Support {
                seccomp: false,
                ..full
            }
            .missing(),
            Some("seccomp")
        );
    }

    /// Runs the program on one call: (arch, nr, arg0) -> return value.
    fn run(p: &[Insn], arch: u32, nr: u32, arg0: u32) -> u32 {
        run_args(p, arch, nr, [arg0, 0, 0])
    }

    fn run_args(p: &[Insn], arch: u32, nr: u32, args: [u32; 3]) -> u32 {
        let (mut pc, mut acc) = (0, 0);
        loop {
            let i = p[pc];
            pc += 1;
            match i.code {
                LD_W_ABS => {
                    acc = match i.k {
                        OFF_NR => nr,
                        OFF_ARCH => arch,
                        OFF_ARG0 => args[0],
                        OFF_ARG1 => args[1],
                        OFF_ARG2 => args[2],
                        k => panic!("load {k}"),
                    }
                }
                JA => pc += i.k as usize,
                JEQ_K | JSET_K => {
                    let hit = if i.code == JEQ_K {
                        acc == i.k
                    } else {
                        acc & i.k != 0
                    };
                    pc += if hit { i.jt } else { i.jf } as usize;
                }
                RET_K => return i.k,
                c => panic!("code {c:#x}"),
            }
        }
    }

    fn abi(name: &str) -> &'static Abi {
        ABIS.iter().find(|a| a.name == name).unwrap()
    }

    #[test]
    fn native_table_matches_libc() {
        let a = abi(NATIVE);
        assert_eq!(a.clone, libc::SYS_clone as u32);
        assert_eq!(a.clone3, libc::SYS_clone3 as u32);
        assert_eq!(a.socket, libc::SYS_socket as u32);
        assert!(a.denied.contains(&(libc::SYS_mount as u32)));
        assert!(a.denied.contains(&(libc::SYS_ptrace as u32)));
        for nr in [
            libc::SYS_fanotify_init,
            libc::SYS_pidfd_getfd,
            libc::SYS_process_madvise,
        ] {
            assert!(a.denied.contains(&(nr as u32)), "{nr}");
        }
        assert_eq!(a.mknodat, libc::SYS_mknodat as u32);
        #[cfg(not(target_arch = "aarch64"))]
        assert_eq!(a.mknod, Some(libc::SYS_mknod as u32));
    }

    /// faz-8/06d3: no leaving the process group; no signal or pidfd for
    /// the runtime (pid 4242, group 4242), any other target allowed.
    #[test]
    fn group_escape_and_runtime_signals_are_refused() {
        let eperm = RET_ERRNO | libc::EPERM as u32;
        let protect = [4242u32, (-4242i32) as u32, 4000, (-4000i32) as u32];
        let p = seccomp_filter(false, &protect);
        for (name, setsid, setpgid, tkill) in [
            ("x86_64", 112, 109, 200),
            ("i386", 66, 57, 238),
            ("aarch64", 157, 154, 130),
            ("arm", 66, 57, 238),
        ] {
            let a = abi(name);
            let at = a.audit_arch;
            for nr in [setsid, setpgid, tkill] {
                assert_eq!(run(&p, at, nr, 0), eperm, "{name} {nr}");
            }
            for &nr in a.signal_pid {
                for &pid in &protect {
                    assert_eq!(run(&p, at, nr, pid), eperm, "{name} {nr} {pid}");
                }
                assert_eq!(run(&p, at, nr, 4243), RET_ALLOW, "{name} {nr}");
                assert_eq!(run(&p, at, nr, 0), RET_ALLOW, "{name} {nr} own group");
            }
        }
        // Native numbers as libc has them.
        let a = abi(NATIVE);
        for nr in [libc::SYS_setsid, libc::SYS_setpgid, libc::SYS_tkill] {
            assert!(a.denied.contains(&(nr as u32)));
        }
        for nr in [
            libc::SYS_kill,
            libc::SYS_tgkill,
            libc::SYS_rt_sigqueueinfo,
            libc::SYS_rt_tgsigqueueinfo,
            libc::SYS_pidfd_open,
        ] {
            assert!(a.signal_pid.contains(&(nr as u32)), "{nr}");
        }
    }

    /// faz-8/06d1: device nodes and non-local sockets without `needs.net`.
    #[test]
    fn devices_and_foreign_sockets_are_refused() {
        let eperm = RET_ERRNO | libc::EPERM as u32;
        let (chr, blk, fifo, reg) = (0o020644, 0o060644, 0o010644, 0o100644);
        for net in [false, true] {
            let p = seccomp_filter(net, &[4242]);
            for a in &ABIS {
                let at = a.audit_arch;
                assert_eq!(
                    run_args(&p, at, a.mknodat, [0, 0, chr]),
                    eperm,
                    "{}",
                    a.name
                );
                assert_eq!(
                    run_args(&p, at, a.mknodat, [0, 0, blk]),
                    eperm,
                    "{}",
                    a.name
                );
                assert_eq!(run_args(&p, at, a.mknodat, [0, 0, fifo]), RET_ALLOW);
                assert_eq!(run_args(&p, at, a.mknodat, [0, 0, reg]), RET_ALLOW);
                if let Some(m) = a.mknod {
                    assert_eq!(run_args(&p, at, m, [0, chr, 0]), eperm, "{}", a.name);
                    assert_eq!(run_args(&p, at, m, [0, fifo, 0]), RET_ALLOW);
                }
                // AF_SMC 43, AF_RDS 21, AF_VSOCK 40, AF_ALG 38.
                for fam in [43, 21, 40, 38, libc::AF_PACKET as u32] {
                    let want = if net { RET_ALLOW } else { eperm };
                    assert_eq!(run(&p, at, a.socket, fam), want, "{} {fam}", a.name);
                }
                let nl = libc::AF_NETLINK as u32;
                assert_eq!(run(&p, at, a.socket, nl), RET_ALLOW, "{}", a.name);
            }
            if !net {
                assert_eq!(run(&p, abi("arm").audit_arch, 102, 1), eperm);
            }
        }
    }

    #[test]
    fn every_abi_is_filtered_with_its_own_numbers() {
        let eperm = RET_ERRNO | libc::EPERM as u32;
        let p = seccomp_filter(false, &[]);
        // (abi, mount, getpid)
        for (name, mount, getpid) in [
            ("x86_64", 165, 39),
            ("i386", 21, 20),
            ("aarch64", 40, 172),
            ("arm", 21, 20),
        ] {
            let a = abi(name).audit_arch;
            assert_eq!(run(&p, a, mount, 0), eperm, "{name} mount");
            assert_eq!(run(&p, a, getpid, 0), RET_ALLOW, "{name} getpid");
            let s = abi(name).socket;
            assert_eq!(run(&p, a, s, libc::AF_INET as u32), eperm, "{name} inet");
            assert_eq!(
                run(&p, a, s, libc::AF_UNIX as u32),
                RET_ALLOW,
                "{name} unix"
            );
            let c = abi(name).clone;
            let ns = libc::CLONE_NEWNET as u32;
            assert_eq!(run(&p, a, c, ns), eperm, "{name} clone ns");
        }
        // i386 socketcall(SYS_SOCKET) and x32 calls.
        assert_eq!(run(&p, abi("i386").audit_arch, 102, 1), eperm);
        assert_eq!(run(&p, abi("i386").audit_arch, 102, 3), RET_ALLOW);
        assert_eq!(run(&p, abi("x86_64").audit_arch, 0x4000_0027, 0), eperm);
        // Unknown arch: everything refused.
        assert_eq!(run(&p, 0x1234, 39, 0), eperm);
        // With network allowed, inet sockets pass.
        let open = seccomp_filter(true, &[]);
        let x = abi("x86_64");
        assert_eq!(
            run(&open, x.audit_arch, x.socket, libc::AF_INET as u32),
            RET_ALLOW
        );
    }

    #[test]
    fn handled_rights_grow_with_abi() {
        assert_eq!(handled_fs(1), FS_V1_ALL);
        assert!(handled_fs(3) & FS_TRUNCATE != 0);
        assert!(FS_FILE_RIGHTS & !handled_fs(3) == 0);
    }
}
