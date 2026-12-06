//! Test plugin used by the runtime's own tests. Not part of a deployment.
//!
//! Modes: `sleep`, `crash <ms>`, `exit0`, `alloc <mb>`, `env`,
//! `ignore-term`, `orphan <pidfile>`, `orphan-crash <pidfile>`,
//! `pub <topic> <interval_us>` (publishes a counter forever),
//! `sub <topic> <count> <outfile>` (checks `count` consecutive records),
//! `sub-crash <topic> <count>` (exits with 5 after `count` records),
//! `open <pub|sub> <topic>` (prints whether the runtime allowed it),
//! `serial-echo <path> <other-path>`, `try-open <path>...`,
//! `i2c <bus> <addr>`, `gpio <chip> <out-line> <in-line>`.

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
            println!(
                "probe chroot={} thread={} spawn={}",
                show(chroot),
                show(thread),
                show(child)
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
