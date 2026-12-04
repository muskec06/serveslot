//! Language independence (faz-1/05): under serveslotd a Rust source feeds a
//! C relay, the C relay feeds a Python relay and the Python relay feeds a Rust
//! sink, all over the shared-memory bus. The C and Python plugins use the
//! SDK files of the pinned Edgeslot rev (scripts/sdk_path.sh). The test is
//! skipped (with a message) when `cc` or `python3` is missing.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use edgeslotd::supervisor::RunAs;
use serveslotd::Config;

const STAGE: &str = env!("CARGO_BIN_EXE_serveslot-stage");
const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

fn which(tool: &str) -> Option<PathBuf> {
    let out = Command::new("sh")
        .args(["-c", &format!("command -v {tool}")])
        .output()
        .ok()?;
    let p = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (out.status.success() && !p.is_empty()).then(|| PathBuf::from(p))
}

fn sdk() -> PathBuf {
    let out = Command::new("bash")
        .arg(format!("{ROOT}/scripts/sdk_path.sh"))
        .output()
        .expect("sdk_path.sh");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    PathBuf::from(String::from_utf8(out.stdout).unwrap().trim())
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
    let (Some(cc), Some(_)) = (which("cc"), which("python3")) else {
        eprintln!("skipped: needs cc and python3");
        return;
    };
    let d = std::env::temp_dir().join(format!("serveslot-polyglot-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    let sdk = sdk();
    let ex = Path::new(ROOT).join("examples/polyglot");

    let relay_c = d.join("relay");
    let ok = Command::new(&cc)
        .args(["-O2", "-Wall", "-Werror", "-I"])
        .arg(sdk.join("c"))
        .arg("-o")
        .arg(&relay_c)
        .arg(ex.join("relay.c"))
        .status()
        .unwrap();
    assert!(ok.success(), "cc relay.c");
    // The sandbox lets a plugin read its own slot folder: the script and
    // edgeslot.py live there, as in Edgeslot's docs/PLUGINS.md.
    let slots = d.join("slots");
    fs::create_dir_all(slots.join("pyrelay")).unwrap();
    fs::copy(ex.join("relay.py"), slots.join("pyrelay/relay.py")).unwrap();
    fs::copy(
        sdk.join("python/edgeslot.py"),
        slots.join("pyrelay/edgeslot.py"),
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
    slot(
        &slots,
        "pyrelay",
        Path::new("relay.py"),
        &["poly/c", "poly/py", "17", "0xB2"],
        &(topic("subscribe", "poly/c") + &topic("publish", "poly/py")),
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
