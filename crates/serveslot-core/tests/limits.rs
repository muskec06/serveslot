//! Memory limits (faz-2/05): a plugin over `memory_mb` is stopped and
//! restarted alone; one under its limit keeps running. Linux without a
//! delegated cgroup uses RLIMIT_DATA (the allocation fails); macOS kills
//! the plugin from the runtime's footprint check (`OutOfMemory`); Windows
//! caps the job's committed memory and the runtime ends the job when the
//! job reports the limit (`OutOfMemory`).

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use serveslot_core::manifest::{self, Loaded};
use serveslot_core::supervisor::{Config, Exit, RunAs, State, Supervisor};

const TESTEE: &str = env!("CARGO_BIN_EXE_serveslot-testee");

fn plugin(dir: &Path, name: &str, mb: u32, limit_mb: u32) -> Loaded {
    let pdir = dir.join(name);
    fs::create_dir_all(&pdir).unwrap();
    let text = format!(
        "name = {name:?}\nversion = \"1\"\nexec = {TESTEE:?}\nargs = [\"alloc\", \"{mb}\"]\n\n\
         [limits]\nmemory_mb = {limit_mb}\n"
    );
    let file = pdir.join("slot.toml");
    fs::write(&file, &text).unwrap();
    Loaded {
        manifest: manifest::parse(&file, &text).unwrap(),
        file,
    }
}

#[test]
fn plugin_over_its_memory_limit_is_stopped_alone() {
    let d = std::env::temp_dir().join(format!("serveslot-limits-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let cfg = Config {
        state_dir: d.join("state"),
        cgroup: false,
        run_as: RunAs::Same,
        stop_grace: Duration::from_millis(200),
        backoff_initial: Duration::from_secs(30),
        ..Config::default()
    };
    let plugins = vec![plugin(&d, "hog", 4096, 32), plugin(&d, "small", 4, 64)];
    let (mut sup, warnings) = Supervisor::new(cfg, plugins).unwrap();
    eprintln!("warnings: {warnings:?}");
    sup.start_all();
    let end = Instant::now() + Duration::from_secs(20);
    let hog_exit = loop {
        sup.tick();
        let st = sup.status();
        if let Some(e) = st[0].last_exit {
            break e;
        }
        assert!(Instant::now() < end, "hog still running: {st:?}");
        std::thread::sleep(Duration::from_millis(20));
    };
    let hog_log = fs::read_to_string(sup.log_path("hog")).unwrap_or_default();
    assert!(!hog_log.contains("allocated 4096 MB"), "{hog_log}");
    if cfg!(any(target_os = "macos", windows)) {
        assert_eq!(hog_exit, Exit::OutOfMemory);
    } else {
        assert!(hog_exit.is_failure(), "{hog_exit:?}");
    }
    // The other plugin is untouched and reached its allocation.
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        sup.tick();
        let log = fs::read_to_string(sup.log_path("small")).unwrap_or_default();
        if log.contains("allocated 4 MB") {
            break;
        }
        assert!(Instant::now() < end, "small: {log}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let st = sup.status();
    assert!(matches!(st[1].state, State::Running { .. }), "{st:?}");
    assert_eq!(st[1].restarts, 0);
    sup.shutdown();
    let _ = fs::remove_dir_all(&d);
}
