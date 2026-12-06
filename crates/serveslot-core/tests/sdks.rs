//! The C and Python SDKs against the runtime and the Rust SDK on one topic:
//! a Rust publisher feeds a C and a Python subscriber, then C and Python
//! publish to each other. Skips when `cc` or `python3` is missing.
#![cfg(unix)] // C and Python SDKs on Windows: faz-3/05b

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

/// Builds the C example and stages the Python one; None if a tool is missing.
fn stage(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let bin = dir.join("c/counter");
    fs::create_dir_all(dir.join("c")).unwrap();
    let built = Command::new("cc")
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
    if Command::new("python3")
        .arg("-c")
        .arg("import socket; socket.recv_fds")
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
    let args: Vec<String> = args.iter().map(|a| format!("{a:?}")).collect();
    let text = format!(
        "name = {name:?}\nversion = \"1\"\nexec = {:?}\nargs = [{}]\n\
         [[{section}]]\ntopic = \"nums\"\nrecord_size = 8\n",
        exec.display().to_string(),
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
