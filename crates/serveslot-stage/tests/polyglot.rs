//! Language independence (faz-1/05): under serveslotd a Rust source feeds a
//! C relay, the C relay feeds a Python relay and the Python relay feeds a Rust
//! sink, all over the shared-memory bus. The C and Python plugins use the
//! single-file SDKs in `sdk/`. The test is
//! skipped (with a message) when `cc` or `python3` is missing (Windows:
//! `clang` or `python`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serveslot_core::supervisor::RunAs;
use serveslotd::Config;

const STAGE: &str = env!("CARGO_BIN_EXE_serveslot-stage");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn which(tool: &str) -> Option<PathBuf> {
    let out = if cfg!(windows) {
        Command::new("where").arg(tool).output().ok()?
    } else {
        Command::new("sh")
            .args(["-c", &format!("command -v {tool}")])
            .output()
            .ok()?
    };
    let text = String::from_utf8(out.stdout).ok()?;
    let p = text.lines().next().unwrap_or("").trim().to_string();
    (out.status.success() && !p.is_empty()).then(|| PathBuf::from(p))
}

/// C compiler and extra flags: clang with the static C runtime on Windows
/// (no DLL outside System32 inside the AppContainer).
#[cfg(unix)]
const CC: (&str, &[&str]) = ("cc", &[]);
#[cfg(windows)]
const CC: (&str, &[&str]) = ("clang", &["-fms-runtime-lib=static"]);
#[cfg(unix)]
const PYTHON: &str = "python3";
#[cfg(windows)]
const PYTHON: &str = "python";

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

/// The Python plugin's exec, extra leading args and `[needs]` lines: the
/// script itself on Unix (`#!` line); on Windows the interpreter, the
/// script as its first argument (the installation must be readable from
/// the AppContainer).
fn python_plugin(script: &str) -> (PathBuf, Vec<String>, String) {
    if cfg!(unix) {
        return (PathBuf::from(script), Vec::new(), String::new());
    }
    let out = Command::new(PYTHON)
        .args([
            "-c",
            "import sys; print(sys.executable); print(sys.base_prefix)",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let mut l = text.lines().map(str::trim);
    let (exe, prefix) = (l.next().unwrap(), l.next().unwrap());
    allow_app_containers(prefix);
    (
        PathBuf::from(exe),
        vec![format!("${{SLOT_DIR}}/{script}")],
        String::new(),
    )
}

fn sdk() -> PathBuf {
    Path::new(ROOT).join("sdk")
}

fn slot(slots: &Path, name: &str, exec: &Path, args: &[&str], extra: &str) {
    fs::create_dir_all(slots.join(name)).unwrap();
    fs::write(
        slots.join(name).join("slot.toml"),
        format!(
            "name = \"{name}\"\nversion = \"1\"\nexec = {:?}\nargs = {args:?}\n\n{extra}",
            exec.display().to_string()
        ),
    )
    .unwrap();
}

fn topic(kind: &str, t: &str) -> String {
    format!("[[{kind}]]\ntopic = \"{t}\"\nrecord_size = 4096\n\n")
}

#[test]
fn rust_c_python_rust_chain() {
    let (Some(cc), Some(_)) = (which(CC.0), which(PYTHON)) else {
        eprintln!("skipped: needs {} and {PYTHON}", CC.0);
        return;
    };
    let d = std::env::temp_dir().join(format!("serveslot-polyglot-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let sdk = sdk();
    let ex = Path::new(ROOT).join("examples/polyglot");

    let relay_c = d.join(format!("relay{}", std::env::consts::EXE_SUFFIX));
    let ok = Command::new(&cc)
        .args(CC.1)
        .args(["-O2", "-Wall", "-Werror", "-I"])
        .arg(sdk.join("c"))
        .arg("-o")
        .arg(&relay_c)
        .arg(ex.join("relay.c"))
        .status()
        .unwrap();
    assert!(ok.success(), "cc relay.c");
    // The sandbox lets a plugin read its own slot folder: the script and
    // serveslot_plugin.py live there, as docs/PLUGINS.md says.
    let slots = d.join("slots");
    fs::create_dir_all(slots.join("pyrelay")).unwrap();
    fs::copy(ex.join("relay.py"), slots.join("pyrelay/relay.py")).unwrap();
    fs::copy(
        sdk.join("python/serveslot_plugin.py"),
        slots.join("pyrelay/serveslot_plugin.py"),
    )
    .unwrap();
    let result = d.join("result.json");
    let (stage, res_s) = (Path::new(STAGE), result.to_str().unwrap());
    slot(
        &slots,
        "src",
        stage,
        &["src", "4096", "1000", "--topic", "poly/in"],
        &topic("publish", "poly/in"),
    );
    slot(
        &slots,
        "crelay",
        &relay_c,
        &["poly/in", "poly/c", "16", "0xC1"],
        &(topic("subscribe", "poly/in") + &topic("publish", "poly/c")),
    );
    let (py_exec, mut py_args, py_needs) = python_plugin("relay.py");
    py_args.extend(["poly/c", "poly/py", "17", "0xB2"].map(String::from));
    let py_args: Vec<&str> = py_args.iter().map(String::as_str).collect();
    slot(
        &slots,
        "pyrelay",
        &py_exec,
        &py_args,
        &(py_needs + &topic("subscribe", "poly/c") + &topic("publish", "poly/py")),
    );
    slot(
        &slots,
        "sink",
        stage,
        &["sink", "4096", "300", res_s, "--topic", "poly/py"],
        &format!(
            "[needs]\nwrite = [{:?}]\n\n{}",
            d.display().to_string(),
            topic("subscribe", "poly/py")
        ),
    );

    let cfg = Config {
        state_dir: d.join("state"),
        backoff_initial: Duration::from_millis(20),
        backoff_max: Duration::from_millis(100),
        cgroup: false,
        run_as: RunAs::Same,
        ..serveslotd::server_config(None)
    };
    let (mut sup, warnings) = serveslotd::start(&slots, cfg).expect("start");
    let end = Instant::now() + Duration::from_secs(20);
    while !result.exists() {
        sup.tick();
        assert!(
            Instant::now() < end,
            "no result; status: {:?}; warnings: {warnings:?}; logs: {}",
            sup.status(),
            ["crelay", "pyrelay", "sink"]
                .iter()
                .map(|n| format!(
                    "{n}: {}",
                    fs::read_to_string(sup.log_path(n)).unwrap_or_default()
                ))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    let restarts: u32 = sup.status().iter().map(|s| s.restarts).sum();
    sup.shutdown();
    let r = fs::read_to_string(&result).unwrap();
    assert!(r.contains("\"records\": 300"), "{r}");
    assert!(r.contains("\"bad\": 0"), "{r}");
    // Byte 16 written by the C relay, byte 17 by the Python relay.
    assert!(r.contains("\"tags\": \"c1b2"), "{r}");
    assert_eq!(restarts, 0);
    let _ = fs::remove_dir_all(&d);
}
