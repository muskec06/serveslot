//! Embedded mode: the application survives plugin crashes; C ABI round trip.

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serveslot::ffi::*;
use serveslot::{Config, Event, Host, RunAs, State};

const RELAY: &str = env!("CARGO_BIN_EXE_serveslot-demo-relay");

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("serveslot-emb-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("slots/relay")).unwrap();
    d
}

fn relay_slot(d: &Path, crash_after: u64) {
    std::fs::write(
        d.join("slots/relay/slot.toml"),
        format!(
            "name = \"relay\"\nversion = \"1\"\nexec = {RELAY:?}\nargs = [\"app/frames\", \"fx/out\", \"{crash_after}\"]\n\n\
             [[subscribe]]\ntopic = \"app/frames\"\nrecord_size = 64\n\n\
             [[publish]]\ntopic = \"fx/out\"\nrecord_size = 64\n"
        ),
    )
    .unwrap();
}

/// Running and not a zombie.
#[cfg(windows)]
fn alive(pid: u32) -> bool {
    let out = Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\""))
}

/// Running and not a zombie.
#[cfg(unix)]
fn alive(pid: u32) -> bool {
    if cfg!(target_os = "linux") {
        return match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
            Ok(s) => s.rsplit(')').next().unwrap().split_whitespace().next() != Some("Z"),
            Err(_) => false,
        };
    }
    let out = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    let stat = String::from_utf8_lossy(&out.stdout);
    let stat = stat.trim();
    !stat.is_empty() && !stat.starts_with('Z')
}

fn field(json: &str, key: &str) -> f64 {
    let at = json.find(&format!("\"{key}\": ")).unwrap() + key.len() + 4;
    json[at..]
        .split([',', '}'])
        .next()
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

#[test]
fn demo_app_keeps_running_while_plugin_crashes() {
    // Under a sanitizer (scripts/sanitize.sh) the relay's per-byte loop runs
    // several times slower: a lower rate keeps this a test of crash
    // isolation, not of the relay's speed.
    let fps = if std::env::var_os("SERVESLOT_SANITIZER").is_some() {
        "250"
    } else {
        "1000"
    };
    let out = Command::new(env!("CARGO_BIN_EXE_serveslot-demo-frames"))
        .args([
            "--frames",
            "1500",
            "--fps",
            fps,
            "--size",
            "4096",
            "--crash-after",
            "400",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(field(&text, "restarts") >= 2.0, "{text}");
    assert_eq!(field(&text, "bad_output"), 0.0, "{text}");
    assert!(field(&text, "received") > 900.0, "{text}");
}

#[test]
fn host_reports_crash_and_restart_and_stops_plugins_on_drop() {
    let d = tmp("events");
    relay_slot(&d, 5);
    let cfg = Config {
        state_dir: d.join("state"),
        run_as: RunAs::Same,
        backoff_initial: Duration::from_millis(20),
        max_failures: 100,
        cgroup: false,
        ..Config::default()
    };
    let host = Host::builder(d.join("slots")).config(cfg).start().unwrap();
    let mut publ = host.publisher("app/frames").unwrap();
    assert!(host.publisher("app/frames").is_err(), "second publisher");
    assert!(host.publisher("fx/out").is_err(), "plugin publishes fx/out");
    let end = Instant::now() + Duration::from_secs(10);
    let mut restarted = false;
    while !restarted {
        assert!(
            Instant::now() < end,
            "no restart; status {:?}",
            host.status()
        );
        let _ = publ.send(&[1u8; 64]);
        std::thread::sleep(Duration::from_millis(5));
        while let Ok(ev) = host.events().try_recv() {
            restarted |= matches!(ev, Event::Started { restarts, .. } if restarts > 0);
        }
    }
    let State::Running { pid } = host.status()[0].state else {
        panic!("not running: {:?}", host.status());
    };
    drop(host);
    let end = Instant::now() + Duration::from_secs(5);
    while alive(pid) {
        assert!(Instant::now() < end, "plugin {pid} survived the host");
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = std::fs::remove_dir_all(&d);
}

fn kill(pid: u32) {
    let ok = if cfg!(windows) {
        Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .status()
    } else {
        Command::new("kill").args(["-9", &pid.to_string()]).status()
    };
    assert!(ok.unwrap().success(), "kill {pid}");
}

/// An idle host sleeps up to a second, but a plugin exit wakes it at once
/// (faz-7/02: pidfd on Linux, kqueue on macOS; Windows polls).
#[test]
fn idle_host_notices_a_plugin_exit_at_once() {
    let d = tmp("exitwake");
    relay_slot(&d, 0);
    let cfg = Config {
        state_dir: d.join("state"),
        run_as: RunAs::Same,
        backoff_initial: Duration::from_millis(20),
        max_failures: 100,
        cgroup: false,
        ..Config::default()
    };
    let host = Host::builder(d.join("slots")).config(cfg).start().unwrap();
    let (mut worst, mut prev) = (Duration::ZERO, 0);
    for round in 0..3 {
        assert!(host.wait_for(Duration::from_secs(10), |s| matches!(
            s[0].state,
            State::Running { pid } if pid != prev
        )));
        let State::Running { pid } = host.status()[0].state else {
            unreachable!()
        };
        prev = pid;
        while host.events().try_recv().is_ok() {}
        std::thread::sleep(Duration::from_millis(1500)); // idle: the long sleep
        kill(pid);
        let t = Instant::now();
        loop {
            let ev = host
                .events()
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_else(|_| panic!("round {round}: no exit event"));
            if matches!(ev, Event::Exited { .. }) {
                break;
            }
        }
        worst = worst.max(t.elapsed());
    }
    eprintln!("exit noticed within {worst:?} (worst of 3)");
    assert!(
        worst < Duration::from_millis(400),
        "exit noticed after {worst:?}"
    );
    drop(host);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
#[allow(unsafe_code)] // exercises the C ABI (FFI boundary)
fn c_abi_round_trip() {
    let d = tmp("ffi");
    relay_slot(&d, 0);
    let slots = CString::new(d.join("slots").to_str().unwrap()).unwrap();
    let state = CString::new(d.join("state").to_str().unwrap()).unwrap();
    let (frames, out) = (c"app/frames", c"fx/out");
    // SAFETY: valid C strings and live handles throughout; each handle is
    // closed exactly once.
    unsafe {
        let host = serveslot_start(slots.as_ptr(), state.as_ptr());
        assert!(!host.is_null());
        let p = serveslot_publisher_open(host, frames.as_ptr());
        let s = serveslot_subscriber_open(host, out.as_ptr());
        assert!(!p.is_null() && !s.is_null());
        assert!(serveslot_publisher_open(host, frames.as_ptr()).is_null());
        let mut buf = [0u8; 64];
        let frame = [100u8; 64];
        let end = Instant::now() + Duration::from_secs(10);
        let n = loop {
            assert!(Instant::now() < end, "nothing came back");
            assert_eq!(serveslot_publish(p, frame.as_ptr(), frame.len()), 0);
            let n = serveslot_recv(s, buf.as_mut_ptr(), buf.len(), 20);
            if n > 0 {
                break n;
            }
        };
        assert_eq!(n, 64);
        assert_eq!(buf[20], 150, "gain applied by the plugin");
        let mut ev: serveslot_event = std::mem::zeroed();
        assert_eq!(serveslot_next_event(host, &mut ev, 1000), 1);
        assert_eq!(ev.kind, SERVESLOT_STARTED);
        assert!(ev.pid > 0);
        assert_eq!(
            std::ffi::CStr::from_ptr(ev.name.as_ptr()).to_str().unwrap(),
            "relay"
        );
        assert_eq!(serveslot_abi_version(), SERVESLOT_ABI_VERSION);
        assert!(serveslot_subscriber_open(host, c"no/such".as_ptr()).is_null());
        let err = std::ffi::CStr::from_ptr(serveslot_last_error())
            .to_str()
            .unwrap();
        assert!(err.contains("no/such"), "{err}");
        serveslot_publisher_close(p);
        serveslot_subscriber_close(s);
        serveslot_stop(host);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The same ABI from a C program linked against libserveslot.so (needs `cc`;
/// skipped with a message otherwise). The C side also sees a plugin crash,
/// the restart and the exit code through `serveslot_next_event`.
#[test]
#[cfg(unix)] // the C SDK on Windows: faz-3/05b
fn c_program_uses_the_abi() {
    if !Command::new("sh")
        .args(["-c", "command -v cc"])
        .output()
        .is_ok_and(|o| o.status.success())
    {
        eprintln!("skipped: needs cc");
        return;
    }
    // The test binary lives under target/<profile>/ (deps/ or, with newer
    // cargo, build/<pkg>/<hash>/); the cdylib is in target/<profile>/.
    let exe_path = std::env::current_exe().unwrap();
    let release = exe_path.ancestors().any(|a| a.ends_with("release"));
    // `cargo test` does not always rebuild the cdylib: build it now (the
    // build lock is free while tests run).
    let mut build = Command::new(env!("CARGO"));
    build.args(["build", "-q", "-p", "serveslot", "--lib"]);
    if release {
        build.arg("--release");
    }
    assert!(build.status().unwrap().success(), "cargo build --lib");
    let lib = format!("libserveslot{}", std::env::consts::DLL_SUFFIX);
    let lib_dir = exe_path
        .ancestors()
        .skip(1)
        .find(|a| a.join(&lib).exists())
        .unwrap_or_else(|| panic!("no {lib} above {exe_path:?}"))
        .to_path_buf();
    let d = tmp("cabi");
    relay_slot(&d, 50);
    let man = env!("CARGO_MANIFEST_DIR");
    let exe = d.join("abi");
    let ok = Command::new("cc")
        .args([
            "-O2",
            "-Wall",
            "-Werror",
            "-I",
            &format!("{man}/include"),
            "-o",
        ])
        .arg(&exe)
        .arg(format!("{man}/tests/c/abi.c"))
        .arg("-L")
        .arg(&lib_dir)
        .arg(format!("-Wl,-rpath,{}", lib_dir.display()))
        .arg("-lserveslot")
        .status()
        .unwrap();
    assert!(ok.success(), "cc abi.c");
    let out = Command::new(&exe)
        .arg(d.join("slots"))
        .arg(d.join("state"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && text.starts_with("abi ok"),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// A signed package of the relay plugin under another name and topics.
#[cfg(target_os = "linux")]
fn relay_package(d: &Path, name: &str, signer: &serveslot_core::sign::Signer) -> PathBuf {
    let src = d.join(format!("pkg-{name}"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("slot.toml"),
        format!(
            "name = \"{name}\"\nversion = \"1\"\nexec = \"serveslot-demo-relay\"\n\
             args = [\"{name}/in\", \"{name}/out\", \"0\"]\n\n\
             [[subscribe]]\ntopic = \"{name}/in\"\nrecord_size = 64\n\n\
             [[publish]]\ntopic = \"{name}/out\"\nrecord_size = 64\n"
        ),
    )
    .unwrap();
    let out = d.join(format!("{name}.slot"));
    serveslot_core::package::pack(&src, &[PathBuf::from(RELAY)], &out, Some(signer)).unwrap();
    out
}

/// Records sent on `input` come back on `output` (through a relay plugin).
#[cfg(target_os = "linux")]
fn round_trip(host: &Host, input: &str, output: &str) -> bool {
    let (Ok(mut p), Ok(mut s)) = (host.publisher(input), host.subscriber(output)) else {
        return false;
    };
    let mut buf = [0u8; 64];
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        let _ = p.send(&[7u8; 64]);
        if s.recv_timeout(&mut buf, Duration::from_millis(20))
            .is_some_and(|n| n > 0)
        {
            return true;
        }
    }
    false
}

#[test]
#[cfg(target_os = "linux")]
fn host_installs_and_removes_signed_packages_while_running() {
    use serveslot::Trust;
    use serveslot_core::sign::Signer;
    let d = tmp("install");
    relay_slot(&d, 0);
    let cfg = Config {
        state_dir: d.join("state"),
        run_as: RunAs::Same,
        cgroup: false,
        ..Config::default()
    };
    let host = Host::builder(d.join("slots")).config(cfg).start().unwrap();
    let (mine, other) = (Signer::from_seed([1; 32]), Signer::from_seed([2; 32]));
    let trust = Trust::Keys(vec![mine.public()]);
    let relay_pid = |h: &Host| {
        h.status()
            .iter()
            .find(|s| s.name == "relay")
            .and_then(|s| match s.state {
                State::Running { pid } => Some(pid),
                _ => None,
            })
    };
    assert!(
        host.wait_for(Duration::from_secs(10), |s| relay_pid(&host).is_some()
            && !s.is_empty())
    );
    let before = relay_pid(&host);

    // A stranger's signature is refused before anything is written.
    let bad = relay_package(&d, "extra", &other);
    assert!(host.install(&bad, &trust).is_err());
    assert!(!d.join("slots/extra").exists());

    let good = relay_package(&d, "extra", &mine);
    let i = host.install(&good, &trust).unwrap();
    assert_eq!((i.name.as_str(), i.version.as_str()), ("extra", "1"));
    assert!(
        host.status()
            .iter()
            .any(|s| s.name == "extra" && matches!(s.state, State::Running { .. })),
        "{:?}",
        host.status()
    );
    // Its topics are new: the application can use them right away.
    assert!(
        round_trip(&host, "extra/in", "extra/out"),
        "no data through extra"
    );
    assert_eq!(relay_pid(&host), before, "the other plugin was restarted");

    host.remove("extra").unwrap();
    assert!(!host.status().iter().any(|s| s.name == "extra"));
    assert!(!d.join("slots/extra").exists(), "slot folder left");
    assert!(host.remove("extra").is_err(), "removed twice");
    assert_eq!(relay_pid(&host), before);

    // install/remove answer only once the status shows the change (the
    // 2-hour embedded soak saw a stale "still running" before the fix).
    for n in 0..20 {
        host.install(&good, &trust)
            .unwrap_or_else(|e| panic!("cycle {n}: {e}"));
        host.remove("extra")
            .unwrap_or_else(|e| panic!("cycle {n}: {e}"));
    }
    drop(host);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
#[cfg(target_os = "linux")]
#[allow(unsafe_code)] // exercises the C ABI (FFI boundary)
fn c_abi_status_install_remove() {
    use serveslot_core::sign::Signer;
    let d = tmp("ffi-install");
    relay_slot(&d, 0);
    let keys = d.join("keys");
    std::fs::create_dir_all(&keys).unwrap();
    let (key, _) = serveslot_core::sign::keygen(&keys.join("app"), "app").unwrap();
    let signer = Signer::load(&key).unwrap();
    std::fs::remove_file(&key).unwrap(); // only *.pub stays trusted
    let pkg = relay_package(&d, "extra", &signer);
    let c = |p: &Path| CString::new(p.to_str().unwrap()).unwrap();
    let (slots, state, pkg, keys) = (c(&d.join("slots")), c(&d.join("state")), c(&pkg), c(&keys));
    // SAFETY: valid C strings, a live host, `out` has room for `cap` entries.
    unsafe {
        let host = serveslot_start(slots.as_ptr(), state.as_ptr());
        assert!(!host.is_null());
        assert_eq!(serveslot_status_get(host, std::ptr::null_mut(), 0), 1);
        assert_eq!(
            serveslot_install(host, pkg.as_ptr(), keys.as_ptr()),
            0,
            "{:?}",
            std::ffi::CStr::from_ptr(serveslot_last_error())
        );
        let mut out: [serveslot_status; 4] = std::mem::zeroed();
        assert_eq!(serveslot_status_get(host, out.as_mut_ptr(), out.len()), 2);
        let extra = out[..2]
            .iter()
            .find(|s| std::ffi::CStr::from_ptr(s.name.as_ptr()).to_bytes() == b"extra")
            .expect("extra in status");
        assert_eq!(extra.state, SERVESLOT_RUNNING);
        assert!(extra.pid > 0);
        assert_eq!(serveslot_remove(host, c"extra".as_ptr()), 0);
        assert_eq!(serveslot_status_get(host, out.as_mut_ptr(), out.len()), 1);
        assert_eq!(serveslot_remove(host, c"extra".as_ptr()), -1);
        serveslot_stop(host);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Run by `plugins_die_when_the_application_is_killed` in a child process:
/// starts a host, writes the plugin's pid, then waits to be killed.
#[test]
#[ignore = "helper process of plugins_die_when_the_application_is_killed"]
fn killed_application_helper() {
    let Some(d) = std::env::var_os("SERVESLOT_KILLED_APP_DIR") else {
        return;
    };
    let d = PathBuf::from(d);
    let cfg = Config {
        state_dir: d.join("state"),
        run_as: RunAs::Same,
        cgroup: false,
        ..Config::default()
    };
    let host = Host::builder(d.join("slots")).config(cfg).start().unwrap();
    assert!(host.wait_for(Duration::from_secs(10), |s| {
        s.iter().all(|p| matches!(p.state, State::Running { .. }))
    }));
    let State::Running { pid } = host.status()[0].state else {
        unreachable!()
    };
    std::fs::write(d.join("pid"), pid.to_string()).unwrap();
    std::thread::sleep(Duration::from_secs(60));
}

#[test]
#[cfg(target_os = "linux")]
fn plugins_die_when_the_application_is_killed() {
    let d = tmp("killed");
    relay_slot(&d, 0);
    let mut app = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "killed_application_helper",
            "--ignored",
            "--nocapture",
        ])
        .env("SERVESLOT_KILLED_APP_DIR", &d)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let end = Instant::now() + Duration::from_secs(20);
    let pid: u32 = loop {
        if let Ok(p) = std::fs::read_to_string(d.join("pid")) {
            break p.trim().parse().unwrap();
        }
        assert!(Instant::now() < end, "helper did not start its plugin");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(alive(pid));
    app.kill().unwrap(); // SIGKILL: no destructor runs
    app.wait().unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while alive(pid) {
        assert!(
            Instant::now() < end,
            "plugin {pid} outlived the killed application"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// Application -> relay -> application with every topic lossless: when the
/// application stops reading, the relay stops and then the application's
/// own sends time out (back-pressure reaches the source); nothing is lost.
#[test]
fn lossless_chain_pushes_back_to_the_application() {
    let d = tmp("lossless");
    std::fs::write(
        d.join("slots/relay/slot.toml"),
        format!(
            "name = \"relay\"\nversion = \"1\"\nexec = {RELAY:?}\nargs = [\"app/in\", \"relay/out\", \"0\"]\n\n\
             [[subscribe]]\ntopic = \"app/in\"\nrecord_size = 64\n\n\
             [[publish]]\ntopic = \"relay/out\"\nrecord_size = 64\ncapacity = 8\nlossless = true\n"
        ),
    )
    .unwrap();
    let cfg = Config {
        state_dir: d.join("state"),
        run_as: RunAs::Same,
        cgroup: false,
        ..Config::default()
    };
    let host = Host::builder(d.join("slots"))
        .config(cfg)
        .lossless("app/in")
        .start()
        .unwrap();
    assert!(host.wait_for(Duration::from_secs(10), |s| s
        .iter()
        .any(|p| matches!(p.state, State::Running { .. }))));
    let mut out = host.subscriber("relay/out").unwrap();
    assert!(out.is_lossless());
    assert!(
        host.subscriber("relay/out").is_err(),
        "a second application reader would share the slot"
    );
    let mut publ = host.publisher("app/in").unwrap();
    assert!(publ.is_lossless());
    publ.set_send_timeout(Some(Duration::from_millis(200)));

    // Wait until the relay has joined app/in, then fill the chain.
    let record = |n: u64| {
        let mut r = [0u8; 64];
        r[..8].copy_from_slice(&n.to_le_bytes());
        r
    };
    let mut buf = [0u8; 64];
    let end = Instant::now() + Duration::from_secs(10);
    let mut sent = 0u64;
    while out
        .recv_timeout(&mut buf, Duration::from_millis(10))
        .is_none()
    {
        assert!(Instant::now() < end, "relay never answered");
        publ.send(&record(sent)).unwrap();
        sent += 1;
    }
    let mut next = u64::from_le_bytes(buf[..8].try_into().unwrap()) + 1;
    let mut timed_out = false;
    for _ in 0..10_000 {
        match publ.send(&record(sent)) {
            Ok(_) => sent += 1,
            Err(e) => {
                assert_eq!(e.kind(), std::io::ErrorKind::TimedOut, "{e}");
                timed_out = true;
                break;
            }
        }
    }
    assert!(
        timed_out,
        "{sent} sends never waited for the stalled reader"
    );

    // Reading again releases the chain; every record arrives once, in order.
    while next < sent {
        let n = out
            .recv_timeout(&mut buf, Duration::from_secs(5))
            .expect("record lost in the chain");
        assert_eq!(n, 64);
        assert_eq!(u64::from_le_bytes(buf[..8].try_into().unwrap()), next);
        next += 1;
    }
    assert_eq!(out.lost(), 0);
    drop(out);
    assert!(host.subscriber("relay/out").is_ok(), "slot freed on drop");
    drop(host);
    let _ = std::fs::remove_dir_all(&d);
}

/// The same back-pressure through the C ABI: serveslot_start_lossless,
/// serveslot_publisher_set_timeout, serveslot_publish returning 1.
#[test]
#[allow(unsafe_code)] // exercises the C ABI (FFI boundary)
fn c_abi_lossless_publish_times_out() {
    let d = tmp("c-lossless");
    std::fs::write(
        d.join("slots/relay/slot.toml"),
        format!(
            "name = \"relay\"\nversion = \"1\"\nexec = {RELAY:?}\nargs = [\"app/in\", \"relay/out\", \"0\"]\n\n\
             [[subscribe]]\ntopic = \"app/in\"\nrecord_size = 64\n\n\
             [[publish]]\ntopic = \"relay/out\"\nrecord_size = 64\ncapacity = 8\nlossless = true\n"
        ),
    )
    .unwrap();
    let slots = CString::new(d.join("slots").to_str().unwrap()).unwrap();
    let state = CString::new(d.join("state").to_str().unwrap()).unwrap();
    let topic = CString::new("app/in").unwrap();
    let list = [topic.as_ptr(), std::ptr::null()];
    let out = CString::new("relay/out").unwrap();
    // SAFETY: valid NUL-terminated strings and a NULL-terminated list.
    unsafe {
        let h = serveslot_start_lossless(slots.as_ptr(), state.as_ptr(), list.as_ptr());
        assert!(!h.is_null());
        let s = serveslot_subscriber_open(h, out.as_ptr());
        assert!(!s.is_null());
        assert!(
            serveslot_subscriber_open(h, out.as_ptr()).is_null(),
            "second lossless reader"
        );
        let p = serveslot_publisher_open(h, topic.as_ptr());
        assert!(!p.is_null());
        assert_eq!(serveslot_publisher_set_timeout(p, 100), 0);
        let rec = [1u8; 64];
        let end = Instant::now() + Duration::from_secs(20);
        let mut r = 0;
        while r != 1 && Instant::now() < end {
            r = serveslot_publish(p, rec.as_ptr(), rec.len());
            assert!(r >= 0);
        }
        assert_eq!(r, 1, "publish never reported a full lossless chain");
        serveslot_publisher_close(p);
        serveslot_subscriber_close(s);
        serveslot_stop(h);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A relay slot moving 1 MiB records on lossless topics both ways.
fn big_relay_slot(d: &Path) {
    std::fs::write(
        d.join("slots/relay/slot.toml"),
        format!(
            "name = \"relay\"\nversion = \"1\"\nexec = {RELAY:?}\nargs = [\"app/in\", \"relay/out\", \"0\"]\n\n\
             [[subscribe]]\ntopic = \"app/in\"\nrecord_size = 1048576\n\n\
             [[publish]]\ntopic = \"relay/out\"\nrecord_size = 1048576\ncapacity = 4\nlossless = true\n"
        ),
    )
    .unwrap();
}

const BIG: usize = 1 << 20;

/// Record `i` as the application writes it: a header with `i`, then bytes
/// the relay's gain maps to `min(255, b * 3 / 2)`.
fn big_fill(r: &mut [u8], i: u64) {
    r[..8].copy_from_slice(&i.to_le_bytes());
    for (k, b) in r[16..].iter_mut().enumerate() {
        *b = ((k as u64 + i) % 251) as u8;
    }
}

fn big_check(r: &[u8], i: u64) {
    assert_eq!(r.len(), BIG);
    assert_eq!(u64::from_le_bytes(r[..8].try_into().unwrap()), i);
    for (k, &b) in r[16..].iter().enumerate() {
        let src = ((k as u64 + i) % 251) as u16;
        assert_eq!(u16::from(b), (src * 3 / 2).min(255), "record {i} byte {k}");
    }
}

/// faz-9/05: application -> relay -> application with 1 MiB records and
/// no copy anywhere: the application writes the record into the ring
/// (`Publisher::loan`), the relay borrows it and writes its output in
/// place, the application reads that where it lies (`Subscriber::borrow`).
#[test]
fn application_and_plugin_move_big_records_by_loan() {
    let d = tmp("loan");
    big_relay_slot(&d);
    let cfg = Config {
        state_dir: d.join("state"),
        run_as: RunAs::Same,
        cgroup: false,
        ..Config::default()
    };
    let host = Host::builder(d.join("slots"))
        .config(cfg)
        .lossless("app/in")
        .start()
        .unwrap();
    let mut out = host.subscriber("relay/out").unwrap();
    let mut publ = host.publisher("app/in").unwrap();
    publ.set_send_timeout(Some(Duration::from_secs(10)));
    // Records before the relay joined have no reader: send until one comes
    // back, then count from there.
    let end = Instant::now() + Duration::from_secs(10);
    let mut sent = 0u64;
    let first = loop {
        assert!(Instant::now() < end, "relay never answered");
        let mut l = publ.loan(BIG).unwrap();
        big_fill(&mut l, sent);
        l.commit();
        sent += 1;
        if let Some(b) = out.borrow_timeout(Duration::from_millis(20)) {
            break u64::from_le_bytes(b[..8].try_into().unwrap());
        }
    };
    let mut next = first + 1;
    for _ in 0..40 {
        let mut l = publ.loan(BIG).unwrap();
        big_fill(&mut l, sent);
        l.commit();
        sent += 1;
        while let Some(b) = out.borrow_timeout(Duration::ZERO) {
            big_check(&b, next);
            assert!(b.intact());
            next += 1;
        }
    }
    while next < sent {
        let b = out
            .borrow_timeout(Duration::from_secs(5))
            .expect("record lost in the chain");
        big_check(&b, next);
        next += 1;
    }
    assert_eq!(out.lost(), 0);
    drop(host);
    let _ = std::fs::remove_dir_all(&d);
}

/// The same through the C ABI: serveslot_publish_begin/commit and
/// serveslot_recv_begin/end.
#[test]
#[allow(unsafe_code)] // exercises the C ABI (FFI boundary)
fn c_abi_moves_big_records_by_loan() {
    let d = tmp("c-loan");
    big_relay_slot(&d);
    let slots = CString::new(d.join("slots").to_str().unwrap()).unwrap();
    let state = CString::new(d.join("state").to_str().unwrap()).unwrap();
    let list = [c"app/in".as_ptr(), std::ptr::null()];
    // SAFETY: valid C strings, a NULL-terminated list and live handles; a
    // lent pointer is used only between its begin and commit/end.
    unsafe {
        let h = serveslot_start_lossless(slots.as_ptr(), state.as_ptr(), list.as_ptr());
        assert!(!h.is_null());
        let s = serveslot_subscriber_open(h, c"relay/out".as_ptr());
        let p = serveslot_publisher_open(h, c"app/in".as_ptr());
        assert!(!s.is_null() && !p.is_null());
        assert_eq!(serveslot_publisher_set_timeout(p, 10_000), 0);
        let mut slot: *mut u8 = std::ptr::null_mut();
        let (mut rec, mut len): (*const u8, usize) = (std::ptr::null(), 0);
        assert_eq!(serveslot_publish_commit(p), -1, "nothing lent");
        assert_eq!(serveslot_recv_end(s), -1, "nothing lent");
        assert_eq!(serveslot_publish_begin(p, BIG + 1, &mut slot), -1);
        // An aborted loan publishes nothing.
        assert_eq!(serveslot_publish_begin(p, BIG, &mut slot), 0);
        assert_eq!(
            serveslot_publish_begin(p, BIG, &mut slot),
            -1,
            "one loan at a time"
        );
        serveslot_publish_abort(p);
        let end = Instant::now() + Duration::from_secs(10);
        let mut sent = 0u64;
        let mut publish = |sent: &mut u64| {
            assert_eq!(serveslot_publish_begin(p, BIG, &mut slot), 0);
            big_fill(std::slice::from_raw_parts_mut(slot, BIG), *sent);
            assert_eq!(serveslot_publish_commit(p), 0);
            *sent += 1;
        };
        let first = loop {
            assert!(Instant::now() < end, "relay never answered");
            publish(&mut sent);
            if serveslot_recv_begin(s, &mut rec, &mut len, 20) == 1 {
                let r = std::slice::from_raw_parts(rec, len);
                let v = u64::from_le_bytes(r[..8].try_into().unwrap());
                assert_eq!(serveslot_recv_end(s), 1);
                break v;
            }
        };
        let mut next = first + 1;
        for _ in 0..20 {
            publish(&mut sent);
            // Read as we go: the lossless chain holds only a few records.
            while serveslot_recv_begin(s, &mut rec, &mut len, 0) == 1 {
                big_check(std::slice::from_raw_parts(rec, len), next);
                assert_eq!(serveslot_recv_end(s), 1);
                next += 1;
            }
        }
        while next < sent {
            assert_eq!(serveslot_recv_begin(s, &mut rec, &mut len, 5000), 1);
            big_check(std::slice::from_raw_parts(rec, len), next);
            assert_eq!(serveslot_recv_end(s), 1);
            next += 1;
        }
        assert_eq!(serveslot_recv_begin(s, &mut rec, &mut len, 0), 0);
        assert_eq!(serveslot_lost(s), 0);
        serveslot_publisher_close(p);
        serveslot_subscriber_close(s);
        serveslot_stop(h);
    }
    let _ = std::fs::remove_dir_all(&d);
}
