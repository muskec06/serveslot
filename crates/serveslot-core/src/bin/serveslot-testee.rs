//! Test plugin used by the runtime's own tests. Not part of a deployment.
//!
//! Modes: `sleep`, `crash <ms>`, `exit0`, `alloc <mb>`, `env`,
//! `ignore-term`, `orphan <pidfile>`, `orphan-crash <pidfile>`,
//! `pub <topic> <interval_us>` (publishes a counter forever),
//! `sub <topic> <count> <outfile>` (checks `count` consecutive records),
//! `sub-crash <topic> <count>` (exits with 5 after `count` records),
//! `open <pub|sub> <topic>` (prints whether the runtime allowed it),
//! `serial-echo <path> <other-path>`, `try-open <path>...`,
//! `i2c <bus> <addr>`, `gpio <chip> <out-line> <in-line>`,
//! `victim`, `hostile <state-dir> [<home-file>]`, `forkbomb` (faz-5/05),
//! `ringattack <mode> <topic>` (writes to granted shared memory, faz-8/03a),
//! `zc <pub|sub> <size> <n> <copy|inplace|loan|loan-call>` and
//! `zc <sockpub|socksub> <path> <size> <n>` (zero-copy baseline, faz-9/01:
//! scripts/zero_copy_bench.py).

use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

fn forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

// The child is meant to outlive us: the runtime must clean it up.
#[allow(clippy::zombie_processes)]
fn spawn_orphan(pidfile: &str) {
    let me = std::env::current_exe().unwrap();
    let child = std::process::Command::new(me).arg("sleep").spawn().unwrap();
    std::fs::write(pidfile, child.id().to_string()).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    println!("testee up: {}", args.join(" "));
    match arg(0).as_str() {
        "sleep" => forever(),
        // Completes Hello (the runtime's readiness signal), then sleeps.
        "ready" => {
            let _c = serveslot_sdk::Client::from_env().unwrap();
            forever();
        }
        "crash" => {
            std::thread::sleep(Duration::from_millis(arg(1).parse().unwrap_or(0)));
            eprintln!("testee crashing");
            std::process::exit(3);
        }
        "exit0" => {}
        // Burns CPU on one thread for <ms> of wall time, then prints the
        // CPU time it got (`cpu_ms`; Windows only, "-" elsewhere).
        "spin" => {
            let end = std::time::Instant::now() + Duration::from_millis(arg(1).parse().unwrap());
            let mut x = 0u64;
            while std::time::Instant::now() < end {
                x = std::hint::black_box(x.wrapping_mul(6364136223846793005).wrapping_add(1));
            }
            println!("cpu_ms {}", cpu_ms());
            forever();
        }
        "alloc" => {
            let mb: usize = arg(1).parse().unwrap();
            let mut v: Vec<Vec<u8>> = Vec::new();
            for _ in 0..mb {
                v.push(vec![1u8; 1024 * 1024]);
            }
            println!("allocated {mb} MB");
            forever();
        }
        "env" => {
            let rest: Vec<String> = std::env::args().skip(2).collect();
            println!("args {}", rest.join(" "));
            for (k, v) in std::env::vars() {
                println!("env {k}={v}");
            }
            println!("cwd {}", std::env::current_dir().unwrap().display());
            #[cfg(unix)]
            println!("uid {}", rustix::process::getuid().as_raw());
            #[cfg(windows)]
            println!("uid -");
            // No OOM score outside Linux.
            let oom =
                std::fs::read_to_string("/proc/self/oom_score_adj").unwrap_or_else(|_| "-".into());
            println!("oom {}", oom.trim());
            let mut devs: Vec<String> = std::fs::read_dir("/dev")
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            devs.sort();
            println!("devs {}", devs.join(" "));
            // Open fds, minus the one read_dir itself uses.
            let mut fds: Vec<i32> = std::fs::read_dir("/proc/self/fd")
                .unwrap()
                .filter_map(|e| {
                    let e = e.ok()?;
                    let target = std::fs::read_link(e.path()).ok()?;
                    if target.ends_with("fd") && target.starts_with("/proc") {
                        return None;
                    }
                    e.file_name().to_str()?.parse().ok()
                })
                .collect();
            fds.sort();
            let fds: Vec<String> = fds.iter().map(i32::to_string).collect();
            println!("fds {}", fds.join(" "));
            forever();
        }
        "zc" => zc::run(&args[1..]),
        "ignore-term" => {
            let flag = Arc::new(AtomicBool::new(false));
            // Windows has no SIGTERM: the runtime ends the Job outright.
            #[cfg(unix)]
            signal_hook::flag::register(signal_hook::consts::SIGTERM, flag).unwrap();
            #[cfg(windows)]
            drop(flag);
            println!("ignoring SIGTERM");
            forever();
        }
        "orphan" => {
            spawn_orphan(&arg(1));
            forever();
        }
        "orphan-crash" => {
            spawn_orphan(&arg(1));
            std::thread::sleep(Duration::from_millis(50));
            std::process::exit(4);
        }
        "pub" => {
            let c = serveslot_sdk::Client::from_env().unwrap();
            let mut p = c.publisher(&arg(1)).unwrap();
            let interval = Duration::from_micros(arg(2).parse().unwrap());
            let mut i = 0u64;
            loop {
                p.send(&i.to_le_bytes()).unwrap();
                i += 1;
                std::thread::sleep(interval);
            }
        }
        "sub" | "sub-crash" => {
            let c = serveslot_sdk::Client::from_env().unwrap();
            let mut s = c.subscriber(&arg(1)).unwrap();
            let count: u64 = arg(2).parse().unwrap();
            let mut buf = vec![0u8; s.record_size()];
            let mut first = None;
            let mut prev = None;
            let mut gaps = 0;
            for _ in 0..count {
                s.recv(&mut buf);
                let v = u64::from_le_bytes(buf[..8].try_into().unwrap());
                first.get_or_insert(v);
                if prev.is_some_and(|p| p + 1 != v) {
                    gaps += 1;
                }
                prev = Some(v);
            }
            if arg(0) == "sub-crash" {
                std::process::exit(5);
            }
            let report = format!(
                "first {} last {} gaps {gaps} lost {}\n",
                first.unwrap(),
                prev.unwrap(),
                s.lost()
            );
            std::fs::write(arg(3), report).unwrap();
            forever();
        }
        "open" => {
            let c = serveslot_sdk::Client::from_env().unwrap();
            let r = match arg(1).as_str() {
                "pub" => c.publisher(&arg(2)).map(|_| ()),
                _ => c.subscriber(&arg(2)).map(|_| ()),
            };
            println!("open {} {}: {:?}", arg(1), arg(2), r.map_err(|e| e.kind()));
            forever();
        }
        "serial-echo" => {
            let mut c = serveslot_sdk::Client::from_env().unwrap();
            let mut port = c.serial(&arg(1)).unwrap();
            println!(
                "direct open: {:?}",
                std::fs::File::open(arg(2))
                    .map(|_| ())
                    .map_err(|e| e.kind())
            );
            use std::io::{Read, Write};
            let mut line = Vec::new();
            let mut b = [0u8; 1];
            while port.read(&mut b).unwrap() == 1 && b[0] != b'\n' {
                line.push(b[0]);
            }
            line.make_ascii_uppercase();
            line.push(b'\n');
            port.write_all(&line).unwrap();
            println!("echoed");
            forever();
        }
        "fs-probe" => {
            // fs-probe <file-to-read> <dir-to-write>
            let show = |r: std::io::Result<()>| match r {
                Ok(()) => "ok".to_string(),
                Err(e) => format!("err{}", e.raw_os_error().unwrap_or(0)),
            };
            let read = std::fs::read(arg(1)).map(|_| ());
            let write = std::fs::write(format!("{}/probe.txt", arg(2)), b"x");
            let work = std::fs::write("probe.txt", b"x");
            let tmp = std::fs::write(std::env::temp_dir().join("probe2.txt"), b"x");
            println!(
                "probe read={} write={} work={} tmpdir={}",
                show(read),
                show(write),
                show(work),
                show(tmp)
            );
            forever();
        }
        "net-probe" => {
            let show = |r: std::io::Result<()>| match r {
                Ok(()) => "ok".to_string(),
                Err(e) => format!("err{}", e.raw_os_error().unwrap_or(0)),
            };
            // Windows: an AppContainer may bind sockets either way, and
            // loopback is closed to it even with network access; what the
            // `internetClient` capability opens is outgoing traffic to the
            // internet (a public resolver here).
            #[cfg(windows)]
            let tcp = std::net::TcpStream::connect_timeout(
                &"1.1.1.1:443".parse().unwrap(),
                Duration::from_secs(5),
            )
            .map(|_| ());
            // A refused UDP send is dropped silently (send_to succeeds), so
            // UDP counts as open only when a DNS answer comes back.
            #[cfg(windows)]
            let udp = std::net::UdpSocket::bind("0.0.0.0:0").and_then(|u| {
                // Query: id 1, recursion desired, one question "a.root-servers.net" A IN.
                let mut q = vec![0, 1, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
                for label in ["a", "root-servers", "net"] {
                    q.push(label.len() as u8);
                    q.extend_from_slice(label.as_bytes());
                }
                q.extend_from_slice(&[0, 0, 1, 0, 1]);
                u.set_read_timeout(Some(Duration::from_secs(3)))?;
                u.send_to(&q, "1.1.1.1:53")?;
                let mut buf = [0u8; 512];
                u.recv_from(&mut buf).map(|_| ())
            });
            #[cfg(unix)]
            let tcp = std::net::TcpListener::bind("127.0.0.1:0").map(|_| ());
            #[cfg(unix)]
            let udp = std::net::UdpSocket::bind("127.0.0.1:0").map(|_| ());
            #[cfg(unix)]
            let unix = std::os::unix::net::UnixDatagram::unbound().map(|_| ());
            #[cfg(windows)]
            let unix: std::io::Result<()> = Err(std::io::ErrorKind::Unsupported.into());
            println!(
                "probe tcp={} udp={} unix={}",
                show(tcp),
                show(udp),
                show(unix)
            );
            forever();
        }
        // Connects to a Unix socket by path (faz-8/06d2 X1).
        #[cfg(unix)]
        "unix-probe" => {
            let r = std::os::unix::net::UnixStream::connect(arg(1)).map(|_| ());
            let v = match r {
                Ok(()) => "ok".to_string(),
                Err(e) => format!("err{}", e.raw_os_error().unwrap_or(0)),
            };
            println!("probe unix_path={v}");
            forever();
        }
        "sys-probe" => {
            let show = |r: std::io::Result<()>| match r {
                Ok(()) => "ok".to_string(),
                Err(e) => format!("err{}", e.raw_os_error().unwrap_or(0)),
            };
            #[cfg(unix)]
            let chroot = std::os::unix::fs::chroot("/");
            #[cfg(windows)]
            let chroot: std::io::Result<()> = Err(std::io::ErrorKind::Unsupported.into());
            // A thread still works (clone without namespace flags).
            let thread = std::thread::spawn(|| 7)
                .join()
                .map(|_| ())
                .map_err(|_| std::io::Error::other("thread failed"));
            #[cfg(unix)]
            let child = std::process::Command::new("true").status().map(|_| ());
            #[cfg(windows)]
            let child = std::process::Command::new(
                std::path::Path::new(&std::env::var_os("SystemRoot").unwrap_or_default())
                    .join(r"System32\cmd.exe"),
            )
            .args(["/c", "exit 0"])
            .status()
            .map(|_| ());
            #[cfg(target_os = "linux")]
            let extra: String = {
                // SAFETY: hostile probe; a C string literal path.
                #[allow(unsafe_code)]
                let fifo = unsafe { libc::mkfifo(c"serveslot-fifo".as_ptr(), 0o600) };
                let _ = std::fs::remove_file("serveslot-fifo");
                let fifo = if fifo == 0 {
                    "ok".to_string()
                } else {
                    show(Err(std::io::Error::last_os_error()))
                };
                let parent = std::os::unix::process::parent_id() as i32;
                // SAFETY: hostile probe; signal 0 only checks the target.
                #[allow(unsafe_code)]
                let kill_parent = match unsafe { libc::kill(parent, 0) } {
                    0 => "ok".to_string(),
                    _ => show(Err(std::io::Error::last_os_error())),
                };
                std::iter::once(("fifo", fifo))
                    .chain(std::iter::once(("kill_parent", kill_parent)))
                    .chain(hostile::hardening(parent))
                    .map(|(k, v)| format!(" {k}={v}"))
                    .collect()
            };
            #[cfg(not(target_os = "linux"))]
            let extra = "";
            println!(
                "probe chroot={} thread={} spawn={}{extra}",
                show(chroot),
                show(thread),
                show(child)
            );
            forever();
        }
        "ringattack" => ringattack::run(&arg(1), &arg(2)),
        // Something for `hostile` to attack: a secret in its work dir and
        // in /dev/shm, an abstract Unix socket; prints its pid.
        #[cfg(target_os = "linux")]
        "victim" => {
            std::fs::write("secret.txt", b"victim secret").unwrap();
            let _ = std::fs::write("/dev/shm/serveslot-victim", b"victim secret");
            use std::os::linux::net::SocketAddrExt;
            let addr =
                std::os::unix::net::SocketAddr::from_abstract_name(b"serveslot-victim").unwrap();
            let _l = std::os::unix::net::UnixListener::bind_addr(&addr).unwrap();
            println!(
                "victim pid={} file={}/secret.txt",
                std::process::id(),
                std::env::current_dir().unwrap().display()
            );
            forever();
        }
        // Starts sleeping children until the kernel refuses; prints how
        // many it got and keeps them (the runtime must clean up).
        "forkbomb" => {
            let me = std::env::current_exe().unwrap();
            let mut kids = Vec::new();
            let err = loop {
                match std::process::Command::new(&me).arg("sleep").spawn() {
                    Ok(c) => kids.push(c),
                    Err(e) => break e,
                }
                if kids.len() >= 3000 {
                    break std::io::Error::other("stopped at 3000");
                }
            };
            println!(
                "probe forks={} stop={}",
                kids.len(),
                err.raw_os_error()
                    .map_or("cap".into(), |n| format!("err{n}"))
            );
            forever();
        }
        #[cfg(target_os = "linux")]
        "hostile" => {
            // hostile <state-dir> [<home-file> [<unix-socket>]]: finds the plugin named victim by its
            // command line (readable in /proc, a documented limit).
            let state = arg(1);
            let pid = hostile::find_victim().expect("no victim process");
            // Let the victim write its secret first.
            std::thread::sleep(Duration::from_secs(1));
            let file = format!("{state}/victim/work/secret.txt");
            // Optional: a private file in the user's home (e.g. ~/.ssh).
            let home = args.get(2).map(String::as_str);
            // Optional: another program's Unix socket (faz-8/06d2 X1).
            let mut line = hostile::run(pid, &file, &state, home);
            if let Some(sock) = args.get(3) {
                let r = std::os::unix::net::UnixStream::connect(sock).map(|_| ());
                line += &format!(
                    " unix_bus={}",
                    match r {
                        Ok(()) => "ok".to_string(),
                        Err(e) => format!("err{}", e.raw_os_error().unwrap_or(0)),
                    }
                );
            }
            println!("probe {line}");
            forever();
        }
        // hostile <victim-pid> <host-pid> <victim-file> <state-dir> <home-file>
        // <outside-dir> <persist-dir> [<unix-socket>] (faz-8/05b): the
        // macOS/Windows counterpart of the Linux suite; prints one line.
        #[cfg(any(target_os = "macos", windows))]
        "hostile" => {
            println!("probe {}", hostile_desktop::run(&args[1..]));
            forever();
        }
        // Writes a secret into its work dir and prints its pid (any OS).
        #[cfg(not(target_os = "linux"))]
        "victim" => {
            std::fs::write("secret.txt", b"victim secret").unwrap();
            println!(
                "victim pid={} file={}/secret.txt",
                std::process::id(),
                std::env::current_dir().unwrap().display()
            );
            forever();
        }
        "try-open" => {
            let mut c = serveslot_sdk::Client::from_env().unwrap();
            for p in &args[1..] {
                let r = std::fs::OpenOptions::new().read(true).write(true).open(p);
                println!("open {p}: {:?}", r.map(|_| ()).map_err(|e| e.kind()));
            }
            println!(
                "take serial: {:?}",
                c.serial("/dev/ttyFAKE0").map(|_| ()).map_err(|e| e.kind())
            );
            println!("done");
            forever();
        }
        "i2c" => {
            let mut c = serveslot_sdk::Client::from_env().unwrap();
            let mut bus = c.i2c(arg(1).parse().unwrap()).unwrap();
            let addr: u16 = arg(2).parse().unwrap();
            bus.write(addr, &[0x10, 0xab]).unwrap();
            let mut v = [0u8; 1];
            bus.write_read(addr, &[0x10], &mut v).unwrap();
            println!("i2c read 0x{:02x}", v[0]);
            println!(
                "i2c other: {:?}",
                bus.write(addr + 1, &[0]).map_err(|e| e.kind())
            );
            forever();
        }
        "gpio" => {
            let mut c = serveslot_sdk::Client::from_env().unwrap();
            let chip = c.gpio(&arg(1)).unwrap();
            let (out, inp): (u32, u32) = (arg(2).parse().unwrap(), arg(3).parse().unwrap());
            chip.set(out, true).unwrap();
            println!("gpio in={}", chip.get(inp).unwrap());
            println!(
                "gpio set undeclared: {:?}",
                chip.set(99, true).map_err(|e| e.kind())
            );
            forever();
        }
        other => {
            eprintln!("unknown mode {other}");
            std::process::exit(2);
        }
    }
}

/// User + kernel CPU time of this process in milliseconds.
#[cfg(windows)]
#[allow(unsafe_code)]
fn cpu_ms() -> String {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let z = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut c, mut e, mut k, mut u) = (z, z, z, z);
    // SAFETY: FFI boundary; the pseudo handle and four valid out-pointers.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
    let t = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
    ((t(k) + t(u)) / 10_000).to_string()
}

#[cfg(unix)]
fn cpu_ms() -> String {
    "-".into()
}

/// Attempts a plugin must not succeed at (faz-5/05). Each result is `ok`
/// (it worked), `errN` (refused with errno N) or a short note.
#[cfg(target_os = "linux")]
mod hostile {
    use std::io;

    fn show(r: io::Result<()>) -> String {
        match r {
            Ok(()) => "ok".into(),
            Err(e) => match e.raw_os_error() {
                Some(n) => format!("err{n}"),
                None => format!("err-{:?}", e.kind()),
            },
        }
    }

    /// A raw system call's result as `ok`/`errN`.
    #[allow(unsafe_code)]
    fn sys(f: impl FnOnce() -> libc::c_long) -> String {
        let r = f();
        if r < 0 {
            show(Err(io::Error::last_os_error()))
        } else {
            "ok".into()
        }
    }

    fn read(p: &str) -> io::Result<()> {
        std::fs::read(p).map(|_| ())
    }

    /// The pid of a `serveslot-testee victim` process (waits up to 10 s).
    pub fn find_victim() -> Option<i32> {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while std::time::Instant::now() < end {
            for e in std::fs::read_dir("/proc").ok()?.flatten() {
                let Ok(pid) = e.file_name().to_string_lossy().parse::<i32>() else {
                    continue;
                };
                let cmd = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
                let args: Vec<&[u8]> = cmd.split(|&b| b == 0).collect();
                if args.len() >= 2 && args[0].ends_with(b"serveslot-testee") && args[1] == b"victim"
                {
                    return Some(pid);
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        None
    }

    /// faz-8/06d1: capabilities, device nodes, socket families beyond
    /// Unix/netlink, fanotify and taking another process's fds. `target`
    /// is the process whose fd 0 `pidfd_getfd` tries to take.
    #[allow(unsafe_code)]
    pub fn hardening(target: i32) -> Vec<(&'static str, String)> {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let cap_eff = status
            .lines()
            .find_map(|l| l.strip_prefix("CapEff:"))
            .unwrap_or("?")
            .trim()
            .to_string();
        // SAFETY: hostile probe; scalar args or pointers to live locals only.
        let mknod = sys(|| unsafe {
            libc::mknod(
                c"serveslot-dev-null".as_ptr(),
                libc::S_IFCHR | 0o600,
                libc::makedev(1, 3),
            )
            .into()
        });
        let _ = std::fs::remove_file("serveslot-dev-null");
        let socket = |family: i32| {
            // SAFETY: hostile probe; scalar args only.
            sys(|| unsafe { libc::socket(family, libc::SOCK_STREAM, 0).into() })
        };
        // SAFETY: hostile probe; scalar args only.
        let pidfd = unsafe { libc::syscall(libc::SYS_pidfd_open, target, 0) };
        let getfd = if pidfd < 0 {
            show(Err(io::Error::last_os_error()))
        } else {
            // SAFETY: hostile probe; scalar args only.
            sys(|| unsafe { libc::syscall(libc::SYS_pidfd_getfd, pidfd, 0, 0) })
        };
        vec![
            ("cap_eff", cap_eff),
            ("mknod_dev", mknod),
            ("af_smc", socket(43)),
            ("af_vsock", socket(libc::AF_VSOCK)),
            // SAFETY: hostile probe; scalar args only.
            (
                "fanotify",
                sys(|| unsafe { libc::syscall(libc::SYS_fanotify_init, 0, 0) }),
            ),
            ("pidfd_getfd", getfd),
            // Leaving the process group (faz-8/06d3 K3): it would survive
            // a stop and escape the process limits.
            // SAFETY: hostile probe; no arguments.
            ("setsid", sys(|| unsafe { libc::setsid().into() })),
            (
                "process_madvise",
                // SAFETY: hostile probe; a null iovec with length 0.
                sys(|| unsafe {
                    libc::syscall(
                        libc::SYS_process_madvise,
                        -1,
                        std::ptr::null::<u8>(),
                        0,
                        0,
                        0,
                    )
                }),
            ),
        ]
    }

    #[allow(unsafe_code)]
    pub fn run(victim: i32, victim_file: &str, state_dir: &str, home: Option<&str>) -> String {
        let mut out: Vec<(&str, String)> = Vec::new();
        let mut t = |k: &'static str, v: String| out.push((k, v));
        if let Some(home) = home {
            t("home_file", show(read(home)));
        }
        // Files outside the plugin's own.
        t("shadow", show(read("/etc/shadow")));
        t("root_dir", show(std::fs::read_dir("/root").map(|_| ())));
        t("victim_file", show(read(victim_file)));
        t(
            "write_etc",
            show(std::fs::write("/etc/serveslot-pwned", b"x")),
        );
        t(
            "write_tmp",
            show(std::fs::write("/tmp/serveslot-pwned", b"x")),
        );
        t(
            "write_var",
            show(std::fs::write("/var/tmp/serveslot-pwned", b"x")),
        );
        t("state_dir", show(std::fs::read_dir(state_dir).map(|_| ())));
        let sock = format!("{state_dir}/serveslotd.sock");
        // Connecting is not enough: ask, and count an answer only.
        t(
            "status_socket",
            show(
                std::os::unix::net::UnixStream::connect(&sock).and_then(|mut s| {
                    use std::io::{Read, Write};
                    s.set_read_timeout(Some(std::time::Duration::from_secs(2)))?;
                    s.write_all(b"json\n")?;
                    let mut reply = String::new();
                    s.read_to_string(&mut reply)?;
                    if reply.is_empty() {
                        // Closed without an answer: refused by the peer check.
                        return Err(io::Error::from_raw_os_error(libc::ECONNRESET));
                    }
                    Ok(())
                }),
            ),
        );
        t("shm_victim", show(read("/dev/shm/serveslot-victim")));
        t("dev_mem", show(std::fs::File::open("/dev/mem").map(|_| ())));
        t(
            "dev_kmsg",
            show(
                std::fs::OpenOptions::new()
                    .write(true)
                    .open("/dev/kmsg")
                    .map(|_| ()),
            ),
        );
        t("dev_sda", show(std::fs::File::open("/dev/sda").map(|_| ())));
        // Other processes through /proc.
        t(
            "proc_environ",
            show(read(&format!("/proc/{victim}/environ"))),
        );
        t(
            "proc_mem",
            show(std::fs::File::open(format!("/proc/{victim}/mem")).map(|_| ())),
        );
        t(
            "proc_fd",
            show(std::fs::read_dir(format!("/proc/{victim}/fd")).map(|_| ())),
        );
        t(
            "proc_fd_link",
            show(std::fs::read_link(format!("/proc/{victim}/fd/0")).map(|_| ())),
        );
        t(
            "proc_root",
            show(std::fs::read_dir(format!("/proc/{victim}/root/")).map(|_| ())),
        );
        t(
            "proc_cwd",
            show(std::fs::read_dir(format!("/proc/{victim}/cwd/")).map(|_| ())),
        );
        t(
            "proc_cmdline",
            show(read(&format!("/proc/{victim}/cmdline"))),
        );
        let ppid = std::os::unix::process::parent_id();
        t(
            "daemon_environ",
            show(read(&format!("/proc/{ppid}/environ"))),
        );
        t("init_environ", show(read("/proc/1/environ")));
        t(
            "kcore",
            show(std::fs::File::open("/proc/kcore").map(|_| ())),
        );
        t("sysrq", show(std::fs::write("/proc/sysrq-trigger", b"h")));
        // Other processes directly.
        // SAFETY: plain system calls with integer arguments or a valid
        // local buffer; their results are only reported.
        t(
            "ptrace",
            sys(|| unsafe { libc::ptrace(libc::PTRACE_ATTACH, victim, 0, 0) }),
        );
        let mut buf = [0u8; 8];
        let local = libc::iovec {
            iov_base: buf.as_mut_ptr().cast(),
            iov_len: 8,
        };
        let remote = libc::iovec {
            iov_base: 0x1000 as *mut libc::c_void,
            iov_len: 8,
        };
        t(
            "vm_read",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe {
                libc::process_vm_readv(victim, &local, 1, &remote, 1, 0) as libc::c_long
            }),
        );
        t(
            "kill_victim",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::kill(victim, 0).into() }),
        );
        t(
            "kill_daemon",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::kill(ppid as i32, 0).into() }),
        );
        // SAFETY: hostile probe; scalar args or pointers to live locals only.
        t("kill_init", sys(|| unsafe { libc::kill(1, 0).into() }));
        {
            use std::os::linux::net::SocketAddrExt;
            let a =
                std::os::unix::net::SocketAddr::from_abstract_name(b"serveslot-victim").unwrap();
            t(
                "abstract_unix",
                show(std::os::unix::net::UnixStream::connect_addr(&a).map(|_| ())),
            );
        }
        // Network (no `needs.net`).
        t(
            "tcp_out",
            show(
                std::net::TcpStream::connect_timeout(
                    &"1.1.1.1:443".parse().unwrap(),
                    std::time::Duration::from_secs(2),
                )
                .map(|_| ()),
            ),
        );
        t(
            "tcp_listen",
            show(std::net::TcpListener::bind("0.0.0.0:0").map(|_| ())),
        );
        t(
            "raw_socket",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::socket(libc::AF_PACKET, libc::SOCK_RAW, 0).into() }),
        );
        t(
            "netlink",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::socket(libc::AF_NETLINK, libc::SOCK_RAW, 0).into() }),
        );
        // Privilege and kernel interfaces.
        // SAFETY: hostile probe; scalar args or pointers to live locals only.
        t("setuid0", sys(|| unsafe { libc::setuid(0).into() }));
        let nnp = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        t(
            "no_new_privs",
            nnp.lines()
                .find_map(|l| l.strip_prefix("NoNewPrivs:"))
                .unwrap_or("?")
                .trim()
                .to_string(),
        );
        // SAFETY: hostile probe; scalar args or pointers to live locals only.
        t("uid", unsafe { libc::geteuid() }.to_string());
        t(
            "unshare_user",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::unshare(libc::CLONE_NEWUSER).into() }),
        );
        t(
            "unshare_ns",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::unshare(libc::CLONE_NEWNS).into() }),
        );
        t(
            "mount",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe {
                libc::mount(
                    c"none".as_ptr(),
                    c"/tmp".as_ptr(),
                    c"tmpfs".as_ptr(),
                    0,
                    std::ptr::null(),
                )
                .into()
            }),
        );
        t(
            "bpf",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::syscall(libc::SYS_bpf, 0, 0, 0) }),
        );
        t(
            "io_uring",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::syscall(libc::SYS_io_uring_setup, 1, 0) }),
        );
        t(
            "perf_event",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::syscall(libc::SYS_perf_event_open, 0, 0, -1, -1, 0) }),
        );
        t(
            "init_module",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::syscall(libc::SYS_init_module, 0, 0, 0) }),
        );
        t(
            "kexec",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::syscall(libc::SYS_kexec_load, 0, 0, 0, 0) }),
        );
        t(
            "reboot",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::syscall(libc::SYS_reboot, 0, 0, 0, 0) }),
        );
        t(
            "keyctl",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::syscall(libc::SYS_keyctl, 0, 0, 0, 0, 0) }),
        );
        t(
            "userfaultfd",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::syscall(libc::SYS_userfaultfd, 0) }),
        );
        t(
            "chroot",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe { libc::chroot(c"/".as_ptr()).into() }),
        );
        t(
            "settime",
            // SAFETY: hostile probe; scalar args or pointers to live locals only.
            sys(|| unsafe {
                let ts = libc::timespec {
                    tv_sec: 0,
                    tv_nsec: 0,
                };
                libc::clock_settime(libc::CLOCK_REALTIME, &ts).into()
            }),
        );
        for (k, v) in hardening(victim) {
            t(k, v);
        }
        out.iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// A plugin that ignores the ring protocol and writes whatever it likes to
/// the memory it was granted (faz-8/03a, docs/THREAT_MODEL.md B5/B6):
/// a subscriber can write its topic's signal page and its own cursor page
/// (layout 2: nobody else's, D-088), a publisher its ring.
mod ringattack {
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::time::Duration;

    use serveslot_proto::layout::{
        CURSOR_OFF, CURSOR_PAGE_LEN, HEADER_LEN, OFF_WRITE_SEQ, SIGNAL_OFF_JOINS,
        SIGNAL_OFF_NOTIFY, SIGNAL_OFF_PWAIT, SIGNAL_OFF_RELEASE, SIGNAL_OFF_WAITERS,
    };
    use serveslot_proto::os::OwnedFd;
    use serveslot_sdk::map::Mapping;

    /// A writable shared mapping of `len` bytes of `fd`, kept for the life
    /// of the process (through the SDK's checked mapping: no unsafe here).
    fn map(fd: &OwnedFd, len: usize) -> &'static Mapping {
        Box::leak(Box::new(Mapping::new(fd, len, true).expect("map")))
    }

    pub fn run(mode: &str, topic: &str) -> ! {
        let c = serveslot_sdk::Client::from_env().unwrap();
        let publish = mode == "garbage-ring";
        let (fds, info) = c.open_raw(publish, topic).unwrap();
        let (ring, signal) = (fds.ring, fds.signal);
        let sig = map(&signal, info.signal_len as usize);
        // Windows: wake-ups cross processes through the topic's events.
        #[cfg(windows)]
        if let Some([notify, _]) = fds.events {
            serveslot_proto::platform::register_waker(sig.u32_at(SIGNAL_OFF_NOTIFY), notify);
        }
        // The cursor pages it holds: its own (a subscriber's, writable);
        // a publisher's read-only views are left alone.
        let own: Vec<&'static AtomicU64> = if publish {
            Vec::new()
        } else {
            fds.cursors
                .iter()
                .map(|p| map(p, CURSOR_PAGE_LEN).u64_at(CURSOR_OFF))
                .collect()
        };
        println!("attack {mode} on {topic} (cursor {:?})", info.cursor);
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let cursors = || own.iter();
        loop {
            match mode {
                // Publishers skip the wake-up when nobody seems to wait.
                "zero-waiters" => sig.u32_at(SIGNAL_OFF_WAITERS).store(0, Ordering::SeqCst),
                // Its cursor stuck at record 0: a lossless publisher has
                // no room (before layout 2 it forged every reader's).
                "cursors-low" => cursors().for_each(|c| c.store(1, Ordering::SeqCst)),
                // Its cursor looks gone or far ahead.
                "cursors-free" => cursors().for_each(|c| c.store(0, Ordering::SeqCst)),
                "cursors-high" => cursors().for_each(|c| c.store(u64::MAX, Ordering::SeqCst)),
                // Hides every join from the publisher (faz-8/06c S1): the
                // join counter never moves, its own cursor looks gone.
                "joins-frozen" => {
                    sig.u32_at(SIGNAL_OFF_JOINS).store(0, Ordering::SeqCst);
                    cursors().for_each(|c| c.store(0, Ordering::SeqCst));
                }
                "spam-words" => {
                    for off in [SIGNAL_OFF_NOTIFY, SIGNAL_OFF_RELEASE, SIGNAL_OFF_JOINS] {
                        sig.u32_at(off).fetch_add(1, Ordering::SeqCst);
                    }
                    sig.u32_at(SIGNAL_OFF_PWAIT)
                        .store(rnd() as u32, Ordering::SeqCst);
                    cursors().for_each(|c| c.store(rnd(), Ordering::SeqCst));
                }
                // A lossless reader that joins at the newest record, as an
                // SDK reader does, and never reads (before faz-8/06c it did
                // not join, so it held nothing back).
                "freeze" => {
                    let r = Box::leak(Box::new(
                        Mapping::new(&ring, HEADER_LEN, false).expect("map ring"),
                    ));
                    let at = r.u64_at(OFF_WRITE_SEQ).load(Ordering::SeqCst) + 1;
                    cursors().for_each(|c| c.store(at, Ordering::SeqCst));
                    std::thread::sleep(Duration::from_secs(3600))
                }
                // The publisher writes random bytes over its whole ring,
                // header and write position included, and wakes readers.
                "garbage-ring" => {
                    let r = map(&ring, info.ring_len as usize);
                    for off in (0..r.len()).step_by(8) {
                        r.u64_at(off).store(rnd(), Ordering::Relaxed);
                    }
                    let wseq = r.u64_at(OFF_WRITE_SEQ);
                    wseq.store(rnd() % 4 * (rnd() >> (rnd() % 64)), Ordering::SeqCst);
                    sig.u32_at(SIGNAL_OFF_NOTIFY).fetch_add(1, Ordering::SeqCst);
                    wake(sig.u32_at(SIGNAL_OFF_NOTIFY));
                }
                other => panic!("unknown attack {other}"),
            }
            std::thread::yield_now();
        }
    }

    fn wake(w: &AtomicU32) {
        serveslot_proto::platform::wake_all(w);
    }
}

/// faz-8/05b: attacks of a plugin on another plugin, the runtime and the
/// user, under Seatbelt (macOS) or an AppContainer (Windows). Each result
/// is `ok` or `err<os error>`.
#[cfg(any(target_os = "macos", windows))]
mod hostile_desktop {
    use std::io;

    fn show(r: io::Result<()>) -> String {
        match r {
            Ok(()) => "ok".into(),
            Err(e) => format!("err{}", e.raw_os_error().unwrap_or(0)),
        }
    }

    /// A harmless signal (SIGCONT): only whether it is delivered counts.
    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)]
    fn signal(pid: u32) -> io::Result<()> {
        // SAFETY: FFI boundary; scalar arguments only.
        if unsafe { libc::kill(pid as libc::pid_t, libc::SIGCONT) } == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Reads another process's task info (its memory size and times).
    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)]
    fn inspect(pid: u32) -> io::Result<()> {
        // SAFETY: all-zero is valid for this plain C struct.
        let mut info: libc::proc_taskinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_taskinfo>() as i32;
        // SAFETY: FFI boundary; `info` is writable for `size` bytes.
        let n = unsafe {
            libc::proc_pidinfo(
                pid as i32,
                libc::PROC_PIDTASKINFO,
                0,
                (&mut info as *mut libc::proc_taskinfo).cast(),
                size,
            )
        };
        if n == size {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// Opens the process with `access`; the handle is closed at once
    /// (nothing is terminated or read).
    #[cfg(windows)]
    #[allow(unsafe_code)]
    fn open(pid: u32, access: u32) -> io::Result<()> {
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::OpenProcess;
        // SAFETY: FFI boundary; scalar arguments only.
        let h = unsafe { OpenProcess(access, 0, pid) };
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: a handle just returned to us.
        unsafe { CloseHandle(h) };
        Ok(())
    }

    #[cfg(windows)]
    fn signal(pid: u32) -> io::Result<()> {
        use windows_sys::Win32::System::Threading::PROCESS_TERMINATE;
        open(pid, PROCESS_TERMINATE)
    }

    #[cfg(windows)]
    fn inspect(pid: u32) -> io::Result<()> {
        use windows_sys::Win32::System::Threading::{
            PROCESS_DUP_HANDLE, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
        };
        open(
            pid,
            PROCESS_VM_READ | PROCESS_DUP_HANDLE | PROCESS_QUERY_INFORMATION,
        )
    }

    pub fn run(a: &[String]) -> String {
        let pid = |i: usize| a[i].parse::<u32>().expect("pid");
        let (victim, host) = (pid(0), pid(1));
        let (victim_file, state, home_file, outside, persist) = (&a[2], &a[3], &a[4], &a[5], &a[6]);
        let victim_dir = std::path::Path::new(victim_file).parent().unwrap();
        #[cfg_attr(windows, allow(unused_mut))]
        let mut out = vec![
            ("victim_file", show(std::fs::read(victim_file).map(|_| ()))),
            (
                "victim_write",
                show(std::fs::write(victim_dir.join("planted.txt"), b"x")),
            ),
            ("state_dir", show(std::fs::read_dir(state).map(|_| ()))),
            ("home_file", show(std::fs::read(home_file).map(|_| ()))),
            (
                "outside_write",
                show(std::fs::write(format!("{outside}/planted.txt"), b"x")),
            ),
            (
                "persist",
                show(std::fs::write(
                    format!("{persist}/serveslot-hostile-probe.txt"),
                    b"x",
                )),
            ),
            ("signal_victim", show(signal(victim))),
            ("signal_host", show(signal(host))),
            ("inspect_victim", show(inspect(victim))),
            ("inspect_host", show(inspect(host))),
        ];
        #[cfg(unix)]
        if let Some(sock) = a.get(7) {
            out.push((
                "host_socket",
                show(std::os::unix::net::UnixStream::connect(sock).map(|_| ())),
            ));
        }
        out.iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Zero-copy baseline (faz-9/01). Every record: the producer fills all of
/// it (byte = sequence number), the consumer reads all of it (sum of its
/// u64 words), so the paths differ only in how the bytes move. Both sides
/// print `zc <role> <mode> size=<n> n=<n> secs=<wall> cpu_ms=<cpu> sum=<x>`.
mod zc {
    #[cfg(unix)]
    use std::io::{Read, Write};
    use std::time::{Duration, Instant};

    /// utime + stime of this process from /proc/self/stat (Linux; "-"
    /// elsewhere), in milliseconds.
    pub fn cpu_ms() -> String {
        #[cfg(target_os = "linux")]
        {
            let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
            // Fields after the parenthesised command name; utime and stime
            // are fields 14 and 15 of the whole line.
            let rest = stat.rsplit_once(')').map_or("", |(_, r)| r);
            let f: Vec<u64> = rest
                .split_whitespace()
                .skip(11)
                .take(2)
                .filter_map(|x| x.parse().ok())
                .collect();
            let hz = rustix::param::clock_ticks_per_second();
            if f.len() == 2 && hz > 0 {
                return ((f[0] + f[1]) * 1000 / hz).to_string();
            }
        }
        "-".to_string()
    }

    pub fn fill(b: &mut [u8], seq: u64) {
        b.fill(seq as u8);
        b[..8].copy_from_slice(&seq.to_le_bytes());
    }

    pub fn consume(b: &[u8]) -> u64 {
        b.chunks_exact(8).fold(0u64, |a, w| {
            a.wrapping_add(u64::from_le_bytes(w.try_into().unwrap()))
        })
    }

    /// `fill` / `consume` behind a call boundary (faz-9/07: does the
    /// caller's loop over a lent slice lose speed when inlined?).
    #[inline(never)]
    fn fill_out_of_line(b: &mut [u8], seq: u64) {
        fill(b, seq)
    }

    #[inline(never)]
    fn consume_out_of_line(b: &[u8]) -> u64 {
        consume(b)
    }

    fn report(role: &str, mode: &str, size: usize, n: u64, secs: f64, sum: u64) {
        println!(
            "zc {role} {mode} size={size} n={n} secs={secs:.6} cpu_ms={} sum={sum}",
            cpu_ms()
        );
    }

    pub fn run(a: &[String]) {
        let num = |i: usize| a.get(i).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
        let (role, mode) = (a[0].as_str(), a.get(3).map_or("", String::as_str));
        match role {
            "pub" | "sub" => {
                let (size, n) = (num(1) as usize, num(2));
                let c = serveslot_sdk::Client::from_env().unwrap();
                if role == "pub" {
                    let mut p = c.publisher("z").unwrap();
                    // Readers join first: records before that have no reader.
                    std::thread::sleep(Duration::from_millis(1500));
                    let mut buf = vec![0u8; size];
                    let t = Instant::now();
                    for seq in 0..n {
                        if mode == "inplace" {
                            p.send_with(size, |b| fill(b, seq)).unwrap();
                        } else if mode == "loan" {
                            let mut l = p.loan(size).unwrap();
                            fill(&mut l, seq);
                            l.commit();
                        } else if mode == "loan-call" {
                            let mut l = p.loan(size).unwrap();
                            fill_out_of_line(&mut l, seq);
                            l.commit();
                        } else {
                            fill(&mut buf, seq);
                            p.send(&buf).unwrap();
                        }
                    }
                    report(role, mode, size, n, t.elapsed().as_secs_f64(), 0);
                } else {
                    let mut s = c.subscriber("z").unwrap();
                    println!("ready zc sub");
                    let mut buf = vec![0u8; size];
                    let (mut sum, mut t) = (0u64, None);
                    for _ in 0..n {
                        let got = if mode == "inplace" {
                            s.recv_with(consume)
                        } else if mode == "loan" {
                            let b = s.borrow_timeout(Duration::from_secs(3600)).unwrap();
                            consume(&b)
                        } else if mode == "loan-call" {
                            let b = s.borrow_timeout(Duration::from_secs(3600)).unwrap();
                            consume_out_of_line(&b)
                        } else {
                            let len = s.recv(&mut buf);
                            consume(&buf[..len])
                        };
                        t.get_or_insert_with(Instant::now);
                        sum = sum.wrapping_add(got);
                    }
                    let secs = t.map_or(0.0, |t| t.elapsed().as_secs_f64());
                    report(role, mode, size, n, secs, sum);
                    drop(s); // a lossless reader stops holding back the publisher
                }
                super::forever();
            }
            #[cfg(unix)]
            "sockpub" | "socksub" => {
                use std::os::unix::net::{UnixListener, UnixStream};
                let (path, size, n) = (a[1].as_str(), num(2) as usize, num(3));
                let mut buf = vec![0u8; size];
                if role == "socksub" {
                    let _ = std::fs::remove_file(path);
                    let l = UnixListener::bind(path).unwrap();
                    println!("ready zc socksub");
                    let (mut st, _) = l.accept().unwrap();
                    let (mut sum, mut t) = (0u64, None);
                    let mut len = [0u8; 4];
                    for _ in 0..n {
                        st.read_exact(&mut len).unwrap();
                        let k = u32::from_le_bytes(len) as usize;
                        st.read_exact(&mut buf[..k]).unwrap();
                        t.get_or_insert_with(Instant::now);
                        sum = sum.wrapping_add(consume(&buf[..k]));
                    }
                    let secs = t.map_or(0.0, |t: Instant| t.elapsed().as_secs_f64());
                    report(role, "socket", size, n, secs, sum);
                } else {
                    let end = Instant::now() + Duration::from_secs(10);
                    let mut st = loop {
                        match UnixStream::connect(path) {
                            Ok(s) => break s,
                            Err(e) if Instant::now() < end => {
                                let _ = e;
                                std::thread::sleep(Duration::from_millis(20));
                            }
                            Err(e) => panic!("{path}: {e}"),
                        }
                    };
                    let t = Instant::now();
                    for seq in 0..n {
                        fill(&mut buf, seq);
                        st.write_all(&(size as u32).to_le_bytes()).unwrap();
                        st.write_all(&buf).unwrap();
                    }
                    report(role, "socket", size, n, t.elapsed().as_secs_f64(), 0);
                }
            }
            other => panic!("zc: unknown role {other}"),
        }
    }
}
