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

fn alive(pid: u32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(s) => s.rsplit(')').next().unwrap().split_whitespace().next() != Some("Z"),
        Err(_) => false,
    }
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
        let mut name = [0 as std::ffi::c_char; 32];
        let (mut kind, mut restarts) = (0, 0);
        assert_eq!(
            serveslot_next_event(
                host,
                name.as_mut_ptr(),
                name.len(),
                &mut kind,
                &mut restarts
            ),
            1
        );
        assert_eq!(kind, SERVESLOT_STARTED);
        assert_eq!(
            std::ffi::CStr::from_ptr(name.as_ptr()).to_str().unwrap(),
            "relay"
        );
        serveslot_publisher_close(p);
        serveslot_subscriber_close(s);
        serveslot_stop(host);
    }
    let _ = std::fs::remove_dir_all(&d);
}
