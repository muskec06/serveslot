//! Signed packages and automatic rollback through the `serveslotd` binary
//! (faz-1/06a): keygen, pack (signed), inspect, install into a slots root
//! watched by a running `serveslotd run`; a crashing version is rolled back
//! to the previous one, a healthy one passes probation, `uninstall` removes
//! the plugin and its slot. On Windows the
//! slot pointers are files (D-041).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const SERVESLOTD: &str = env!("CARGO_BIN_EXE_serveslotd");
const SOURCE: &str = env!("CARGO_BIN_EXE_serveslot-demo-source");
const SINK: &str = env!("CARGO_BIN_EXE_serveslot-demo-sink");

fn cli(args: &[&str]) -> (bool, String) {
    let out = Command::new(SERVESLOTD).args(args).output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.success(), text)
}

/// Packs version `version` of plugin `src` running `bin` (signed with `key`).
fn pack(d: &Path, version: &str, bin: &str, key: &Path, health: &str) -> PathBuf {
    let dir = d.join(format!("pkg-{version}"));
    fs::create_dir_all(&dir).unwrap();
    let exec = Path::new(bin).file_name().unwrap().to_str().unwrap();
    fs::write(
        dir.join("slot.toml"),
        format!(
            "name = \"src\"\nversion = \"{version}\"\nexec = \"{exec}\"\n\n{health}\
             [[publish]]\ntopic = \"demo/count\"\nrecord_size = 8\n"
        ),
    )
    .unwrap();
    let out = d.join(format!("src-{version}.slot"));
    let (ok, text) = cli(&[
        "pack",
        dir.to_str().unwrap(),
        "-o",
        out.to_str().unwrap(),
        "--bin",
        bin,
        "--sign",
        key.to_str().unwrap(),
    ]);
    assert!(ok, "pack {version}: {text}");
    out
}

fn wait(what: &str, secs: u64, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(secs);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

struct Daemon(Child);
impl Drop for Daemon {
    fn drop(&mut self) {
        // Windows: no SIGTERM; the plugins end with serveslotd's job objects.
        #[cfg(unix)]
        let _ = Command::new("kill")
            .args(["-TERM", &self.0.id().to_string()])
            .status();
        #[cfg(windows)]
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn signed_install_and_rollback() {
    let d = std::env::temp_dir().join(format!("serveslot-pkg-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("trusted")).unwrap();
    fs::create_dir_all(d.join("empty-trust")).unwrap();
    let (root, log) = (d.join("slots"), d.join("serveslotd.log"));
    fs::create_dir_all(&root).unwrap();

    let (ok, text) = cli(&["keygen", d.join("release").to_str().unwrap()]);
    assert!(
        ok && text.contains(serveslotd::package::DEFAULT_TRUST_DIR),
        "{text}"
    );
    fs::copy(d.join("release.pub"), d.join("trusted/release.pub")).unwrap();
    let key = d.join("release.key");
    let v1 = pack(&d, "1", SOURCE, &key, "");
    let (ok, text) = cli(&["inspect", v1.to_str().unwrap()]);
    assert!(ok && text.contains("src"), "{text}");

    let install = |pkg: &Path, trust: &str| {
        cli(&[
            "install",
            pkg.to_str().unwrap(),
            "--root",
            root.to_str().unwrap(),
            "--trust",
            d.join(trust).to_str().unwrap(),
        ])
    };
    // A key that is not trusted: refused, nothing installed.
    let (ok, text) = install(&v1, "empty-trust");
    assert!(!ok, "{text}");
    assert!(!root.join("src/current").exists());
    let (ok, text) = install(&v1, "trusted");
    assert!(ok && text.contains("src 1 installed"), "{text}");

    let mut cmd = Command::new(SERVESLOTD);
    cmd.args(["run", root.to_str().unwrap(), "--state-dir"])
        .arg(d.join("state"))
        .env_remove("NOTIFY_SOCKET")
        .env_remove("JOURNAL_STREAM")
        .stdout(Stdio::null())
        .stderr(fs::File::create(&log).unwrap());
    let _daemon = Daemon(cmd.spawn().unwrap());
    let logged = |s: &str| fs::read_to_string(&log).unwrap_or_default().contains(s);
    wait("src running", 10, || logged("src Running"));

    let update = || fs::read_to_string(root.join("src/update.json")).unwrap_or_default();
    let current =
        || serveslot_core::install::read_link(&root.join("src"), "current").unwrap_or_default();
    // Version 2 crashes at start (the sink binary without its argument).
    let v2 = pack(&d, "2", SINK, &key, "");
    let (ok, text) = install(&v2, "trusted");
    assert!(ok && text.contains("previous 1"), "{text}");
    wait("rollback of 2", 20, || update().contains("rolled_back"));
    let u = update();
    assert!(
        u.contains("\"tried\": \"2\"") && u.contains("\"running\": \"1\""),
        "{u}"
    );
    assert_eq!(current(), "1");
    assert!(!root.join("src/2").exists(), "failed version removed");

    // Version 3 is healthy and passes a 1 s probation.
    let v3 = pack(&d, "3", SOURCE, &key, "[health]\nstable_seconds = 1\n\n");
    let (ok, text) = install(&v3, "trusted");
    assert!(ok, "{text}");
    wait("probation of 3", 20, || {
        let u = update();
        u.contains("\"event\": \"ok\"") && u.contains("\"3\"")
    });
    assert_eq!(current(), "3");

    // Uninstall (faz-3/07d): the daemon stops the plugin and deletes the slot.
    let (ok, text) = cli(&["uninstall", "nope", "--root", root.to_str().unwrap()]);
    assert!(!ok, "{text}");
    let (ok, text) = cli(&["uninstall", "src", "--root", root.to_str().unwrap()]);
    assert!(ok, "{text}");
    wait("removal of src", 20, || !root.join("src").exists());
    wait("removal logged", 5, || logged("src: removed"));
    drop(_daemon);
    let _ = fs::remove_dir_all(&d);
}
