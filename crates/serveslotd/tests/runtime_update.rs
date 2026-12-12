//! The runtime's own update through signed packages (faz-1/06b): serveslotd
//! runs from `<runtime-root>/serveslotd/current/serveslotd run ...
//! --runtime-root <runtime-root>` under a small stand-in for the service
//! manager (`Restart=always`). A new healthy version replaces the process
//! with `execve` (same pid); a version that dies during its trial is rolled
//! back when it is started again. The plugin gap of the healthy update
//! (last heartbeat of the old plugin process to the first of the new one)
//! is printed as `MEASURE`.
#![cfg(unix)] // the runtime update on Windows goes through the service: faz-3/06c

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SERVESLOTD: &str = env!("CARGO_BIN_EXE_serveslotd");

fn cli(args: &[&str]) -> (bool, String) {
    let out = Command::new(SERVESLOTD).args(args).output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

fn wait(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Packs and installs runtime version `version` (executable `bin`, which
/// must be named `serveslotd`) into `root`.
fn install(d: &Path, root: &Path, version: &str, bin: &Path) -> String {
    let dir = d.join(format!("rt-{version}"));
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("slot.toml"),
        format!(
            "name = \"serveslotd\"\nversion = \"{version}\"\nexec = \"serveslotd\"\n\n\
             [health]\nstable_seconds = 1\n"
        ),
    )
    .unwrap();
    let pkg = d.join(format!("serveslotd-{version}.slot"));
    let s = |p: &Path| p.to_str().unwrap().to_string();
    let (ok, text) = cli(&[
        "pack",
        &s(&dir),
        "-o",
        &s(&pkg),
        "--bin",
        &s(bin),
        "--sign",
        &s(&d.join("release.key")),
    ]);
    assert!(ok, "pack {version}: {text}");
    let (ok, text) = cli(&[
        "install",
        &s(&pkg),
        "--root",
        &s(root),
        "--trust",
        &s(&d.join("trusted")),
    ]);
    assert!(ok, "install {version}: {text}");
    text
}

/// Starts `<root>/serveslotd/current/serveslotd` again whenever it exits,
/// like systemd's `Restart=always`; records each start's pid.
struct Manager {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    starts: Arc<Mutex<Vec<u32>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Manager {
    fn start(rt: &Path, slots: &Path, state: &Path, log: &Path) -> Manager {
        let (stop, child, starts) = Default::default();
        let (s, c, st) = (Arc::clone(&stop), Arc::clone(&child), Arc::clone(&starts));
        let exe = rt.join("serveslotd/current/serveslotd");
        let args: Vec<PathBuf> = vec![
            "run".into(),
            slots.into(),
            "--state-dir".into(),
            state.into(),
            "--runtime-root".into(),
            rt.into(),
        ];
        let log = log.to_path_buf();
        let thread = std::thread::spawn(move || {
            let s: Arc<AtomicBool> = s;
            let c: Arc<Mutex<Option<Child>>> = c;
            let st: Arc<Mutex<Vec<u32>>> = st;
            while !s.load(Ordering::Relaxed) {
                let err = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&log)
                    .unwrap();
                let ch = Command::new(&exe)
                    .args(&args)
                    .env_remove("NOTIFY_SOCKET")
                    .env_remove("JOURNAL_STREAM")
                    .stdout(Stdio::null())
                    .stderr(err)
                    .spawn()
                    .unwrap();
                st.lock().unwrap().push(ch.id());
                *c.lock().unwrap() = Some(ch);
                loop {
                    std::thread::sleep(Duration::from_millis(10));
                    let mut g = c.lock().unwrap();
                    match g.as_mut().map(|ch| ch.try_wait()) {
                        Some(Ok(Some(_))) | None => break,
                        _ => {}
                    }
                }
                std::thread::sleep(Duration::from_millis(100)); // RestartSec
            }
        });
        Manager {
            stop,
            child,
            starts,
            thread: Some(thread),
        }
    }

    fn starts(&self) -> Vec<u32> {
        self.starts.lock().unwrap().clone()
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(ch) = self.child.lock().unwrap().as_mut() {
            let _ = Command::new("kill")
                .args(["-TERM", &ch.id().to_string()])
                .status();
            let _ = ch.wait();
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// `(plugin pid, ns timestamp)` from the heartbeat file.
fn beat(file: &Path) -> Option<(u32, u64)> {
    let s = fs::read_to_string(file).ok()?;
    let mut it = s.split_whitespace();
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

#[test]
fn runtime_updates_in_place_and_rolls_back_a_crashing_version() {
    let d = std::env::temp_dir().join(format!("serveslot-rtup-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let (rt, slots, out) = (d.join("runtime"), d.join("slots"), d.join("out"));
    for p in [&rt, &slots, &out, &d.join("trusted"), &d.join("bad")] {
        fs::create_dir_all(p).unwrap();
    }
    fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
    fs::set_permissions(&out, fs::Permissions::from_mode(0o777)).unwrap();
    let (ok, text) = cli(&[
        "keygen",
        d.join("release").to_str().unwrap(),
        "--allow",
        "serveslotd",
        "--allow",
        "*",
    ]);
    assert!(ok, "{text}");
    fs::copy(d.join("release.pub"), d.join("trusted/release.pub")).unwrap();

    // One plugin writing "<pid> <ns>" every 10 ms.
    fs::create_dir_all(slots.join("beat")).unwrap();
    let file = out.join("beat");
    fs::write(
        slots.join("beat/slot.toml"),
        format!(
            "name = \"beat\"\nversion = \"1\"\nexec = \"/bin/sh\"\n\
             args = [\"-c\", \"while :; do echo $$ $(date +%s%N) > {o}/b.tmp && mv {o}/b.tmp {o}/beat; sleep 0.01; done\"]\n\n\
             [needs]\nwrite = [\"{o}\"]\n",
            o = out.display()
        ),
    )
    .unwrap();

    install(&d, &rt, "1", Path::new(SERVESLOTD));
    let log = d.join("serveslotd.log");
    let mgr = Manager::start(&rt, &slots, &d.join("state"), &log);
    wait("first heartbeat", 20, || beat(&file).is_some());
    let first = mgr.starts();
    assert_eq!(first.len(), 1);
    let update = || fs::read_to_string(rt.join("serveslotd/update.json")).unwrap_or_default();
    let current = || {
        fs::read_link(rt.join("serveslotd/current"))
            .map(|p| p.display().to_string())
            .unwrap_or_default()
    };

    // Healthy version 2: exec in place, same pid, plugin restarted once.
    let (old_pid, _) = beat(&file).unwrap();
    install(&d, &rt, "2", Path::new(SERVESLOTD));
    let (mut last_old, mut first_new) = (0u64, None);
    let end = Instant::now() + Duration::from_secs(20);
    while first_new.is_none() {
        assert!(Instant::now() < end, "no new plugin heartbeat after update");
        if let Some((pid, ts)) = beat(&file) {
            if pid == old_pid {
                last_old = ts;
            } else {
                first_new = Some(ts);
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    let gap_ms = first_new.unwrap().saturating_sub(last_old) as f64 / 1e6;
    println!("MEASURE runtime update plugin gap ms {gap_ms:.1}");
    wait("trial of 2", 20, || {
        let u = update();
        u.contains("\"event\": \"ok\"") && u.contains("\"2\"")
    });
    assert_eq!(current(), "2");
    assert_eq!(
        mgr.starts(),
        first,
        "update kept the process (exec, no restart)"
    );
    let l = fs::read_to_string(&log).unwrap();
    assert!(l.contains("runtime 1 -> 2"), "{l}");

    // Version 3 dies during its trial (first start fails), and is rolled back
    // to 2 when the manager starts it again.
    let bad = d.join("bad/serveslotd");
    let marker = d.join("bad/ran");
    fs::write(
        &bad,
        format!(
            "#!/bin/sh\n\
             if [ \"$1\" = --version ]; then echo serveslotd 3-bad; exit 0; fi\n\
             if [ ! -e {m} ]; then touch {m}; exec {r} \"$@\" --state-dir /dev/null/x; fi\n\
             exec {r} \"$@\"\n",
            m = marker.display(),
            r = SERVESLOTD
        ),
    )
    .unwrap();
    fs::set_permissions(&bad, fs::Permissions::from_mode(0o755)).unwrap();
    install(&d, &rt, "3", &bad);
    wait("rollback of 3", 30, || update().contains("rolled_back"));
    let u = update();
    assert!(
        u.contains("\"tried\": \"3\"") && u.contains("\"running\": \"2\""),
        "{u}"
    );
    assert_eq!(current(), "2");
    let now_ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64;
    wait("plugin running after rollback", 20, || {
        beat(&file).is_some_and(|(_, ts)| ts > now_ns)
    });
    assert!(marker.exists());
    drop(mgr);
    let _ = fs::remove_dir_all(&d);
}
