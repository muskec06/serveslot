//! Data bus through the real runtime: plugins are separate processes.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serveslot_core::manifest::{self, Loaded};
use serveslot_core::supervisor::{Config, RunAs, State, Supervisor};

const TESTEE: &str = env!("CARGO_BIN_EXE_serveslot-testee");

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("serveslot-bus-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn plugin(dir: &Path, name: &str, args: &[&str], extra: &str) -> Loaded {
    let pdir = dir.join("plugins").join(name);
    fs::create_dir_all(&pdir).unwrap();
    let args: Vec<String> = args.iter().map(|a| format!("{a:?}")).collect();
    let text = format!(
        "name = {name:?}\nversion = \"1\"\nexec = {TESTEE:?}\nargs = [{}]\n{extra}",
        args.join(", ")
    );
    // Test plugins write their reports into the test folder.
    let text = with_write(text, dir);
    let file = pdir.join("slot.toml");
    fs::write(&file, &text).unwrap();
    Loaded {
        manifest: manifest::parse(&file, &text).unwrap(),
        file,
    }
}

fn cfg(dir: &Path) -> Config {
    Config {
        state_dir: dir.join("state"),
        backoff_initial: Duration::from_millis(20),
        stop_grace: Duration::from_millis(200),
        cgroup: false,
        run_as: RunAs::Same,
        ..Config::default()
    }
}

fn wait_file(sup: &mut Supervisor, p: &Path) -> String {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        sup.tick();
        if let Ok(s) = fs::read_to_string(p) {
            if s.ends_with('\n') {
                return s;
            }
        }
        assert!(
            Instant::now() < end,
            "no {}: {:?}",
            p.display(),
            sup.status()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

const PUB: &str = "[[publish]]\ntopic = \"count\"\nrecord_size = 64\n";
const SUB: &str = "[[subscribe]]\ntopic = \"count\"\nrecord_size = 64\n";

#[test]
fn one_publisher_three_subscribers_and_a_crashing_one() {
    let d = tmp("fanout");
    let mut plugins = vec![plugin(&d, "source", &["pub", "count", "200"], PUB)];
    let outs: Vec<PathBuf> = (0..3).map(|i| d.join(format!("sub{i}.txt"))).collect();
    for (i, out) in outs.iter().enumerate() {
        plugins.push(plugin(
            &d,
            &format!("sink{i}"),
            &["sub", "count", "500", out.to_str().unwrap()],
            SUB,
        ));
    }
    plugins.push(plugin(&d, "crashy", &["sub-crash", "count", "20"], SUB));
    let (mut sup, _) = Supervisor::new(cfg(&d), plugins).unwrap();
    sup.start_all();
    for out in &outs {
        let r = wait_file(&mut sup, out);
        assert!(r.contains("gaps 0 lost 0"), "{r}");
    }
    let st = sup.status();
    let source = st.iter().find(|s| s.name == "source").unwrap();
    assert!(matches!(source.state, State::Running { .. }), "{st:?}");
    assert_eq!(
        source.restarts, 0,
        "publisher must not notice subscriber crashes"
    );
    let crashy = st.iter().find(|s| s.name == "crashy").unwrap();
    // The crash was seen: restarted already, or still in its back-off
    // right after exiting (the restart counter moves on the restart).
    assert!(
        crashy.restarts >= 1 || (crashy.state == State::Backoff && crashy.last_exit.is_some()),
        "{st:?}"
    );
    sup.shutdown();
}

#[test]
fn undeclared_topic_is_refused() {
    let d = tmp("deny");
    let p = plugin(&d, "nosy", &["open", "sub", "count"], "");
    let src = plugin(&d, "source", &["pub", "count", "1000"], PUB);
    let (mut sup, _) = Supervisor::new(cfg(&d), vec![p, src]).unwrap();
    sup.start_all();
    let log = sup.log_path("nosy");
    let end = Instant::now() + Duration::from_secs(10);
    let text = loop {
        sup.tick();
        let s = fs::read_to_string(&log).unwrap_or_default();
        if s.contains("open sub count:") {
            break s;
        }
        assert!(Instant::now() < end, "{s}");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(
        text.contains("open sub count: Err(PermissionDenied)"),
        "{text}"
    );
    sup.shutdown();
}

/// Adds `dir` to the manifest's `needs.write` (the sandbox allows only the
/// work dir otherwise).
fn with_write(text: String, dir: &Path) -> String {
    let line = format!("write = [{:?}]\n", dir.display().to_string());
    if text.contains("[needs]\n") {
        text.replacen("[needs]\n", &format!("[needs]\n{line}"), 1)
    } else {
        format!("{text}\n[needs]\n{line}")
    }
}
