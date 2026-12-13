//! The C and Python SDKs against the runtime and the Rust SDK on one topic:
//! a Rust publisher feeds a C and a Python subscriber, then C and Python
//! publish to each other. Skips when `cc` or `python3` is missing
//! (Windows: `clang` or `python`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serveslot_core::manifest::{self, Loaded};
use serveslot_core::supervisor::{Config, RunAs, Supervisor};

const TESTEE: &str = env!("CARGO_BIN_EXE_serveslot-testee");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const N: u32 = 1500;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("serveslot-sdk-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// The C compiler and its extra flags: `cc` on Unix; on Windows clang
/// (MSVC target) with the static C runtime, so the plugin needs no DLL
/// outside System32 inside its AppContainer.
#[cfg(unix)]
const CC: (&str, &[&str]) = ("cc", &[]);
#[cfg(windows)]
const CC: (&str, &[&str]) = ("clang", &["-fms-runtime-lib=static"]);

#[cfg(unix)]
const PYTHON: &str = "python3";
#[cfg(windows)]
const PYTHON: &str = "python";

/// The Python interpreter and its installation folder (`sys.base_prefix`),
/// which a sandboxed plugin must be able to read on Windows.
fn python() -> Option<(String, String)> {
    let out = Command::new(PYTHON)
        .args([
            "-c",
            "import sys; print(sys.executable); print(sys.base_prefix)",
        ])
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let mut lines = text.lines();
    Some((lines.next()?.trim().into(), lines.next()?.trim().into()))
}

/// Windows: lets every AppContainer read the Python installation, once per
/// test binary (Program Files already allows this; the CI's tool cache
/// does not). Granting it per plugin through `needs.read` would rewrite
/// the ACL of the whole tree at every start.
fn allow_app_containers(prefix: &str) {
    if !cfg!(windows) {
        return;
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let ok = Command::new("icacls")
            .args([prefix, "/grant", "*S-1-15-2-1:(OI)(CI)RX", "/Q"])
            .status()
            .unwrap();
        assert!(ok.success(), "icacls {prefix}");
    });
}

/// Builds the C example and stages the Python one; None if a tool is missing.
fn stage(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let bin = dir.join(format!("c/counter{}", std::env::consts::EXE_SUFFIX));
    fs::create_dir_all(dir.join("c")).unwrap();
    let built = Command::new(CC.0)
        .args(CC.1)
        .args(["-O2", "-Wall", "-Wextra", "-Werror", "-std=c11", "-I"])
        .arg(Path::new(ROOT).join("sdk/c"))
        .arg("-o")
        .arg(&bin)
        .arg(Path::new(ROOT).join("examples/sdk/c/counter.c"))
        .status();
    match built {
        Ok(s) => assert!(s.success(), "C example failed to build"),
        Err(_) => return None,
    }
    let probe = if cfg!(windows) {
        "import ctypes.wintypes"
    } else {
        "import socket; socket.recv_fds"
    };
    if Command::new(PYTHON)
        .arg("-c")
        .arg(probe)
        .status()
        .map_or(true, |s| !s.success())
    {
        return None;
    }
    // Marker: plugin() copies the Python files into the plugin's folder,
    // the only place (besides system dirs) its sandbox lets it read.
    Some((bin, PathBuf::from(PY)))
}

const PY: &str = "counter.py";

fn plugin(dir: &Path, name: &str, exec: &Path, args: &[&str], section: &str) -> Loaded {
    plugin_with(dir, name, exec, args, section, "")
}

/// `extra`: more lines of the topic entry (e.g. `lossless = true`).
fn plugin_with(
    dir: &Path,
    name: &str,
    exec: &Path,
    args: &[&str],
    section: &str,
    extra: &str,
) -> Loaded {
    let pdir = dir.join("plugins").join(name);
    fs::create_dir_all(&pdir).unwrap();
    if exec == Path::new(PY) {
        let root = Path::new(ROOT);
        fs::copy(
            root.join("sdk/python/serveslot_plugin.py"),
            pdir.join("serveslot_plugin.py"),
        )
        .unwrap();
        fs::copy(root.join("examples/sdk/python/counter.py"), pdir.join(PY)).unwrap();
    }
    let mut args: Vec<String> = args.iter().map(|a| format!("{a:?}")).collect();
    let mut exec = exec.display().to_string();
    // Windows runs no script directly: the interpreter is the executable,
    // and its installation must be readable from the sandbox.
    if cfg!(windows) && exec == PY {
        let (python, prefix) = python().unwrap();
        args.insert(0, format!("{:?}", format!("${{SLOT_DIR}}/{PY}")));
        allow_app_containers(&prefix);
        exec = python;
    }
    let text = format!(
        "name = {name:?}\nversion = \"1\"\nexec = {exec:?}\nargs = [{}]\n\
         [[{section}]]\ntopic = \"nums\"\nrecord_size = 8\n{extra}",
        args.join(", ")
    );
    let file = pdir.join("slot.toml");
    fs::write(&file, &text).unwrap();
    Loaded {
        manifest: manifest::parse(&file, &text).unwrap(),
        file,
    }
}

/// Runs the plugins until every subscriber printed its summary.
fn summaries(dir: &Path, plugins: Vec<Loaded>, subs: &[&str]) -> Vec<String> {
    let cfg = Config {
        state_dir: dir.join("state"),
        stop_grace: Duration::from_millis(300),
        cgroup: false,
        run_as: RunAs::Same,
        ..Config::default()
    };
    let (mut sup, _) = Supervisor::new(cfg, plugins).unwrap();
    sup.start_all();
    let mut out = Vec::new();
    for name in subs {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            sup.tick();
            let log = fs::read_to_string(sup.log_path(name)).unwrap_or_default();
            if let Some(l) = log.lines().find(|l| l.starts_with("summary ")) {
                out.push(l.to_string());
                break;
            }
            assert!(Instant::now() < end, "{name}: {log}\n{:?}", sup.status());
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    sup.shutdown();
    out
}

fn check(line: &str) {
    assert!(line.contains(&format!("n={N} ")), "{line}");
    assert!(
        line.contains(" gaps=0 ") && line.ends_with(" lost=0"),
        "{line}"
    );
}

#[test]
fn rust_publisher_c_and_python_subscribers() {
    let d = tmp("rust-pub");
    let Some((c, py)) = stage(&d) else {
        eprintln!("SKIP: cc or python3 (3.9+) missing");
        return;
    };
    let n = N.to_string();
    let plugins = vec![
        plugin(
            &d,
            "rs-pub",
            Path::new(TESTEE),
            &["pub", "nums", "500"],
            "publish",
        ),
        plugin(&d, "c-sub", &c, &["sub", "nums", &n], "subscribe"),
        plugin(&d, "py-sub", &py, &["sub", "nums", &n], "subscribe"),
    ];
    for l in summaries(&d, plugins, &["c-sub", "py-sub"]) {
        check(&l);
    }
}

#[test]
fn c_and_python_publish_to_each_other() {
    for (pub_lang, sub_lang) in [("c", "py"), ("py", "c")] {
        let d = tmp(&format!("{pub_lang}-pub"));
        let Some((c, py)) = stage(&d) else {
            eprintln!("SKIP: cc or python3 (3.9+) missing");
            return;
        };
        let exe = |lang| if lang == "c" { c.clone() } else { py.clone() };
        let n = N.to_string();
        let plugins = vec![
            plugin(
                &d,
                "pub",
                &exe(pub_lang),
                &["pub", "nums", "500"],
                "publish",
            ),
            plugin(&d, "sub", &exe(sub_lang), &["sub", "nums", &n], "subscribe"),
        ];
        let l = summaries(&d, plugins, &["sub"]).remove(0);
        assert!(l.starts_with(&format!("summary {sub_lang} ")), "{l}");
        check(&l);
    }
}

/// Lossless topic, small ring, publishers as fast as they go: without the
/// cursor protocol a slow (Python) reader would miss records. Every SDK
/// reads and writes it without a gap.
const LOSSLESS: &str = "capacity = 8\nlossless = true\n";

#[test]
fn lossless_rust_publisher_c_and_python_subscribers() {
    let d = tmp("lossless-rust-pub");
    let Some((c, py)) = stage(&d) else {
        eprintln!("SKIP: cc or python3 (3.9+) missing");
        return;
    };
    let n = N.to_string();
    let plugins = vec![
        plugin_with(
            &d,
            "rs-pub",
            Path::new(TESTEE),
            &["pub", "nums", "0"],
            "publish",
            LOSSLESS,
        ),
        plugin(&d, "c-sub", &c, &["sub", "nums", &n], "subscribe"),
        plugin(&d, "py-sub", &py, &["sub", "nums", &n], "subscribe"),
    ];
    for l in summaries(&d, plugins, &["c-sub", "py-sub"]) {
        check(&l);
    }
}

#[test]
fn lossless_c_and_python_publish_to_each_other() {
    for (pub_lang, sub_lang) in [("c", "py"), ("py", "c")] {
        let d = tmp(&format!("lossless-{pub_lang}-pub"));
        let Some((c, py)) = stage(&d) else {
            eprintln!("SKIP: cc or python3 (3.9+) missing");
            return;
        };
        let exe = |lang| if lang == "c" { c.clone() } else { py.clone() };
        let n = N.to_string();
        let plugins = vec![
            plugin_with(
                &d,
                "pub",
                &exe(pub_lang),
                &["pub", "nums", "0"],
                "publish",
                LOSSLESS,
            ),
            plugin(&d, "sub", &exe(sub_lang), &["sub", "nums", &n], "subscribe"),
        ];
        let l = summaries(&d, plugins, &["sub"]).remove(0);
        assert!(l.starts_with(&format!("summary {sub_lang} ")), "{l}");
        check(&l);
    }
}

/// faz-9/03, 04: the C and Python SDKs' borrow APIs on both ends, lossless
/// and lossy: written in place by a C or Python plugin, read in place by
/// both and copied by the other, every record in order.
#[test]
fn borrow_apis_write_and_read_in_place() {
    for (extra, interval) in [(LOSSLESS, "0"), ("", "500")] {
        for pub_lang in ["c", "py"] {
            let d = tmp(&format!("lend-{pub_lang}-{}", extra.is_empty()));
            let Some((c, py)) = stage(&d) else {
                eprintln!("SKIP: cc or python3 (3.9+) missing");
                return;
            };
            let exe = if pub_lang == "c" { &c } else { &py };
            let n = N.to_string();
            let sub = |name, exe: &Path, mode| {
                plugin_with(&d, name, exe, &[mode, "nums", &n], "subscribe", extra)
            };
            let plugins = vec![
                plugin_with(
                    &d,
                    "pub",
                    exe,
                    &["lend-pub", "nums", interval],
                    "publish",
                    extra,
                ),
                sub("c-lend", &c, "lend"),
                sub("py-lend", &py, "lend"),
                sub("c-sub", &c, "sub"),
                sub("py-sub", &py, "sub"),
            ];
            for l in summaries(&d, plugins, &["c-lend", "py-lend", "c-sub", "py-sub"]) {
                check(&l);
            }
        }
    }
}

/// One attack of a hostile plugin on a topic shared with an honest Rust
/// publisher and Rust, C and Python subscribers (faz-8/03a,
/// docs/THREAT_MODEL.md B5/B6). Returns what happened within `secs`:
/// which victims finished their `N` records, and whether any crashed.
fn attack(c: &Path, py: &Path, mode: &str, lossless: bool, secs: u64) -> String {
    let d = tmp(&format!("attack-{mode}-{lossless}"));
    let extra = if lossless {
        "capacity = 8\nlossless = true\n"
    } else {
        ""
    };
    let n = N.to_string();
    let report = d.join("rs-sub.txt");
    let report_s = report.display().to_string();
    let hostile_pub = mode == "garbage-ring";
    let mut plugins = vec![
        plugin_with(&d, "c-sub", c, &["sub", "nums", &n], "subscribe", extra),
        // faz-9/03: the C reader that borrows records in place.
        plugin_with(&d, "c-lend", c, &["lend", "nums", &n], "subscribe", extra),
        plugin_with(&d, "py-sub", py, &["sub", "nums", &n], "subscribe", extra),
        // faz-9/04: the Python reader that borrows records in place.
        plugin_with(&d, "py-lend", py, &["lend", "nums", &n], "subscribe", extra),
        plugin_with(
            &d,
            "rs-sub",
            Path::new(TESTEE),
            &["sub", "nums", &n, &report_s],
            "subscribe",
            &format!("{extra}[needs]\nwrite = [{:?}]\n", d.display().to_string()),
        ),
        plugin_with(
            &d,
            "hostile",
            Path::new(TESTEE),
            &["ringattack", mode, "nums"],
            if hostile_pub { "publish" } else { "subscribe" },
            extra,
        ),
    ];
    if !hostile_pub {
        plugins.push(plugin_with(
            &d,
            "rs-pub",
            Path::new(TESTEE),
            &["pub", "nums", "1000"],
            "publish",
            extra,
        ));
    }
    let cfg = Config {
        state_dir: d.join("state"),
        stop_grace: Duration::from_millis(300),
        cgroup: false,
        run_as: RunAs::Same,
        // Longer than a subscriber's longest sleep (4 s): a missed wake-up
        // must not look like a stall.
        lossless_stall: Some(Duration::from_secs(5)),
        ..Config::default()
    };
    let (mut sup, _) = Supervisor::new(cfg, plugins).unwrap();
    sup.start_all();
    let end = Instant::now() + Duration::from_secs(secs);
    let done = |sup: &Supervisor, name: &str| -> bool {
        if name == "rs-sub" {
            return report.exists();
        }
        fs::read_to_string(sup.log_path(name))
            .unwrap_or_default()
            .lines()
            .any(|l| l.starts_with("summary "))
    };
    let victims = ["c-sub", "c-lend", "py-sub", "py-lend", "rs-sub"];
    // Restarts counted until a victim finished: a lossless reader that
    // stops reading afterwards is restarted by the stall guard, rightly.
    let mut restarts_at_finish = [None; 5];
    let restarts = |sup: &Supervisor, name: &str| {
        sup.status()
            .into_iter()
            .find(|s| s.name == name)
            .unwrap()
            .restarts
    };
    while Instant::now() < end && restarts_at_finish.iter().any(Option::is_none) {
        sup.tick();
        for (i, v) in victims.iter().enumerate() {
            if restarts_at_finish[i].is_none() && done(&sup, v) {
                restarts_at_finish[i] = Some(restarts(&sup, v));
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    sup.tick();
    let status = sup.status();
    let attacked = fs::read_to_string(sup.log_path("hostile"))
        .unwrap_or_default()
        .contains("attack ");
    let hostile = status.iter().find(|s| s.name == "hostile").unwrap();
    let mut parts = vec![format!(
        "{{\"attack\": {mode:?}, \"lossless\": {lossless}, \"hostile_ran\": {attacked}, \
         \"hostile_state\": {:?}",
        format!("{:?}", hostile.state)
    )];
    for (i, v) in victims.into_iter().enumerate() {
        let st = status.iter().find(|s| s.name == v).unwrap();
        let summary = if v == "rs-sub" {
            fs::read_to_string(&report).unwrap_or_default()
        } else {
            fs::read_to_string(sup.log_path(v))
                .unwrap_or_default()
                .lines()
                .find(|l| l.starts_with("summary "))
                .unwrap_or("")
                .to_string()
        };
        parts.push(format!(
            "\"{v}\": {{\"finished\": {}, \"restarts\": {}, \"state\": {:?}, \"summary\": {:?}}}",
            done(&sup, v),
            restarts_at_finish[i].unwrap_or(st.restarts),
            format!("{:?}", st.state),
            summary.trim()
        ));
    }
    if std::env::var_os("SERVESLOT_ATTACK_KEEP").is_some() {
        eprintln!(
            "rs-sub log: {}",
            fs::read_to_string(sup.log_path("rs-sub")).unwrap_or_default()
        );
    }
    sup.shutdown();
    let _ = fs::remove_dir_all(&d);
    format!("{}}}", parts.join(", "))
}

/// faz-8/03a: a hostile plugin writes the shared memory it was granted.
/// Asserted: no victim crashes (memory safety). Recorded, not asserted:
/// whether the victims still get their records (liveness), as JSON lines
/// in $SERVESLOT_ATTACK_OUT if set.
#[test]
fn hostile_plugin_on_shared_memory() {
    /// C and Python (copying and borrowing) and Rust readers.
    const VICTIMS: usize = 5;
    let d = tmp("attacks");
    let Some((c, py)) = stage(&d) else {
        eprintln!("SKIP: cc or python3 (3.9+) missing");
        return;
    };
    let only = std::env::var("SERVESLOT_ATTACK_ONLY").ok();
    // (attack, lossless topic, expectation): 2 = every victim reads every
    // record without a restart, 1 = victims finish without a restart,
    // 0 = known limit, victims may stall: garbage from the publisher
    // itself. Since layout 2 (D-088) a reader writes only its own cursor
    // page, so the cursor attacks hurt the attacker alone.
    let cases = [
        ("zero-waiters", false, 2),
        ("spam-words", false, 2),
        ("garbage-ring", false, 0),
        ("freeze", true, 2),
        ("cursors-low", true, 2),
        ("cursors-free", true, 2),
        ("cursors-high", true, 2),
        ("zero-waiters", true, 2),
        ("spam-words", true, 2),
        ("joins-frozen", true, 2),
    ];
    let mut lines = Vec::new();
    for (mode, lossless, expect) in cases {
        if only.as_deref().is_some_and(|o| o != mode) {
            continue;
        }
        let line = attack(&c, &py, mode, lossless, 60);
        eprintln!("{line}");
        assert!(line.contains("\"hostile_ran\": true"), "{line}");
        if expect >= 1 {
            assert_eq!(
                line.matches("\"finished\": true").count(),
                VICTIMS,
                "stalled: {line}"
            );
            assert_eq!(
                line.matches("\"restarts\": 0").count(),
                VICTIMS,
                "crashed: {line}"
            );
        }
        if expect == 2 {
            let clean =
                line.matches("gaps=0 lost=0").count() + line.matches("gaps 0 lost 0").count();
            assert_eq!(clean, VICTIMS, "records lost: {line}");
        }
        lines.push(line);
    }
    if let Ok(out) = std::env::var("SERVESLOT_ATTACK_OUT") {
        fs::write(out, lines.join("\n") + "\n").unwrap();
    }
}

/// faz-8/06c K2: a lossless reader that keeps holding the publisher back
/// is killed by the stall guard each time, and after `max_failures` kills
/// it stays down, even when each instance lived longer than `stable_after`.
#[test]
fn stall_guard_gives_up_on_a_reader_that_always_stalls() {
    let d = tmp("stall-escalation");
    let plugins = vec![
        plugin_with(
            &d,
            "frozen",
            Path::new(TESTEE),
            // Its cursor pinned at record 0: the publisher never has room.
            &["ringattack", "cursors-low", "nums"],
            "subscribe",
            LOSSLESS,
        ),
        plugin_with(
            &d,
            "rs-pub",
            Path::new(TESTEE),
            &["pub", "nums", "1000"],
            "publish",
            LOSSLESS,
        ),
    ];
    let cfg = Config {
        state_dir: d.join("state"),
        stop_grace: Duration::from_millis(200),
        cgroup: false,
        run_as: RunAs::Same,
        max_failures: 3,
        backoff_initial: Duration::from_millis(20),
        backoff_max: Duration::from_millis(50),
        // Shorter than one stall: no kill resets the count by itself.
        stable_after: Duration::from_millis(100),
        lossless_stall: Some(Duration::from_millis(300)),
        ..Config::default()
    };
    let (mut sup, _) = Supervisor::new(cfg, plugins).unwrap();
    sup.start_all();
    let end = Instant::now() + Duration::from_secs(30);
    let state = |sup: &Supervisor| {
        let s = sup
            .status()
            .into_iter()
            .find(|s| s.name == "frozen")
            .unwrap();
        format!("{:?}", s.state)
    };
    while Instant::now() < end && !state(&sup).starts_with("Failed") {
        sup.tick();
        std::thread::sleep(Duration::from_millis(20));
    }
    let st = state(&sup);
    let log = fs::read_to_string(sup.log_path("frozen")).unwrap_or_default();
    let publog = fs::read_to_string(sup.log_path("rs-pub")).unwrap_or_default();
    sup.shutdown();
    let _ = fs::remove_dir_all(&d);
    assert!(
        st.contains("held back a lossless publisher 3 times"),
        "{st}\n{log}\n{publog}"
    );
}
