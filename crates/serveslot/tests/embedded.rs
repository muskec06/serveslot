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
    let out = Command::new(env!("CARGO_BIN_EXE_serveslot-demo-frames"))
        .args([
            "--frames",
            "1500",
            "--fps",
            "1000",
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
