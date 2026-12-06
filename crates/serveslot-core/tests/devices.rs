//! Device capabilities: declared devices arrive as fds, nothing else is
//! reachable. Uses the fake device provider (pty serial, in-memory I2C/GPIO).

use std::fs;
#[cfg(unix)]
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serveslot_core::devices::FakeDevices;
use serveslot_core::manifest::{self, Loaded};
use serveslot_core::supervisor::{Config, RunAs, Supervisor};

const TESTEE: &str = env!("CARGO_BIN_EXE_serveslot-testee");

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("serveslot-dev-{}-{name}", std::process::id()));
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
        stop_grace: Duration::from_millis(200),
        cgroup: false,
        run_as: RunAs::Same,
        ..Config::default()
    }
}

fn wait_log(sup: &mut Supervisor, name: &str, needle: &str) -> String {
    let path = sup.log_path(name);
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        sup.tick();
        let s = fs::read_to_string(&path).unwrap_or_default();
        if s.contains(needle) {
            return s;
        }
        assert!(
            Instant::now() < end,
            "{name} log lacks {needle:?}: {s}\n{:?}",
            sup.status()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

const SERIAL: &str = "[needs]\nserial = [{ path = \"/dev/ttyFAKE0\", baud = 9600 }]\n";

#[test]
#[cfg(unix)] // pty serial ports and uids are Unix-only
fn declared_serial_port_works_through_its_fd_only() {
    let d = tmp("serial");
    let fake = FakeDevices::new();
    let master = fake.add_serial("/dev/ttyFAKE0").unwrap();
    let slave = fake.serial_slave_path("/dev/ttyFAKE0").unwrap();
    let p = plugin(
        &d,
        "modem",
        &["serial-echo", "/dev/ttyFAKE0", slave.to_str().unwrap()],
        SERIAL,
    );
    let (mut sup, _) = Supervisor::with_devices(cfg(&d), vec![p], Arc::new(fake)).unwrap();
    sup.start_all();
    let log = wait_log(&mut sup, "modem", "direct open:");
    if sup.isolation().dev_hidden {
        assert!(log.contains("direct open: Err(NotFound)"), "{log}");
    }
    let mut m = fs::File::from(master);
    m.write_all(b"hello\n").unwrap();
    let mut got = [0u8; 6];
    m.read_exact(&mut got).unwrap();
    assert_eq!(&got, b"HELLO\n");
    sup.shutdown();
}

#[test]
#[cfg(unix)] // pty serial ports and uids are Unix-only
fn undeclared_device_is_unreachable() {
    let d = tmp("deny");
    let fake = FakeDevices::new();
    fake.add_serial("/dev/ttyFAKE0").unwrap();
    let slave = fake.serial_slave_path("/dev/ttyFAKE0").unwrap();
    let p = plugin(
        &d,
        "nosy",
        &["try-open", slave.to_str().unwrap(), "/dev/null", "/dev/tty"],
        "",
    );
    let (mut sup, _) = Supervisor::with_devices(cfg(&d), vec![p], Arc::new(fake)).unwrap();
    if !sup.isolation().dev_hidden {
        // CI runs this file again as root (see .github/workflows/check.yml).
        eprintln!("SKIP: no mount namespaces without root");
        return;
    }
    sup.start_all();
    let log = wait_log(&mut sup, "nosy", "done");
    assert!(
        log.contains(&format!("open {}: Err(NotFound)", slave.display())),
        "{log}"
    );
    assert!(log.contains("open /dev/tty: Err(NotFound)"), "{log}");
    assert!(log.contains("open /dev/null: Ok(())"), "{log}");
    assert!(log.contains("take serial: Err(PermissionDenied)"), "{log}");
    sup.shutdown();
}

#[test]
#[cfg(unix)] // pty serial ports and uids are Unix-only
fn two_plugins_claiming_one_port_do_not_start() {
    let d = tmp("conflict");
    let fake = FakeDevices::new();
    fake.add_serial("/dev/ttyFAKE0").unwrap();
    let a = plugin(&d, "a", &["sleep"], SERIAL);
    let b = plugin(&d, "b", &["sleep"], SERIAL);
    let err = Supervisor::with_devices(cfg(&d), vec![a, b], Arc::new(fake))
        .err()
        .expect("conflict must be refused");
    assert!(
        err.to_string()
            .contains("serial port /dev/ttyFAKE0 already claimed"),
        "{err}"
    );
}

#[test]
fn missing_device_fails_the_plugin_only() {
    let d = tmp("missing");
    let a = plugin(&d, "a", &["sleep"], SERIAL);
    let b = plugin(&d, "b", &["sleep"], "");
    let (mut sup, _) =
        Supervisor::with_devices(cfg(&d), vec![a, b], Arc::new(FakeDevices::new())).unwrap();
    sup.start_all();
    let st = sup.status();
    assert!(
        matches!(&st[0].state, serveslot_core::supervisor::State::Failed(r) if r.contains("serial /dev/ttyFAKE0")),
        "{st:?}"
    );
    assert!(matches!(
        st[1].state,
        serveslot_core::supervisor::State::Running { .. }
    ));
    sup.shutdown();
}

#[test]
fn fake_i2c_only_declared_addresses() {
    let d = tmp("i2c");
    let fake = FakeDevices::new();
    fake.add_i2c_chip(1, 0x48);
    fake.add_i2c_chip(1, 0x49);
    let p = plugin(
        &d,
        "sensor",
        &["i2c", "1", "72"],
        "[needs]\ni2c = [{ bus = 1, addresses = [0x48] }]\n",
    );
    let (mut sup, _) = Supervisor::with_devices(cfg(&d), vec![p], Arc::new(fake.clone())).unwrap();
    sup.start_all();
    let log = wait_log(&mut sup, "sensor", "i2c other");
    assert!(log.contains("i2c read 0xab"), "{log}");
    assert!(log.contains("i2c other: Err(PermissionDenied)"), "{log}");
    assert_eq!(fake.i2c_reg(1, 0x48, 0x10), Some(0xab));
    assert_eq!(fake.i2c_reg(1, 0x49, 0x10), Some(0));
    sup.shutdown();
}

#[test]
fn fake_gpio_lines() {
    let d = tmp("gpio");
    let fake = FakeDevices::new();
    fake.set_gpio("gpiochip0", 5, true);
    let p = plugin(
        &d,
        "blinker",
        &["gpio", "gpiochip0", "17", "17"],
        "[needs]\ngpio = [{ chip = \"gpiochip0\", lines = [17], direction = \"output\" }]\n",
    );
    let (mut sup, _) = Supervisor::with_devices(cfg(&d), vec![p], Arc::new(fake.clone())).unwrap();
    sup.start_all();
    let log = wait_log(&mut sup, "blinker", "gpio set undeclared");
    assert!(log.contains("gpio in=true"), "{log}");
    assert!(
        log.contains("gpio set undeclared: Err(PermissionDenied)"),
        "{log}"
    );
    assert!(fake.gpio("gpiochip0", 17));
    sup.shutdown();
}

#[test]
#[cfg(unix)] // pty serial ports and uids are Unix-only
fn plugins_run_as_nobody_with_private_dev() {
    let d = tmp("nobody");
    // nobody must be able to reach the executable (CI homes are 0750).
    use std::os::unix::fs::PermissionsExt;
    let exe = d.join("testee");
    fs::copy(TESTEE, &exe).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    let mut p = plugin(&d, "envy", &["env"], "");
    p.manifest.exec = exe.to_str().unwrap().into();
    let mut c = cfg(&d);
    c.run_as = RunAs::Auto;
    let (mut sup, _) = Supervisor::with_devices(c, vec![p], Arc::new(FakeDevices::new())).unwrap();
    let iso = sup.isolation();
    sup.start_all();
    let log = wait_log(&mut sup, "envy", "devs ");
    if let Some(uid) = iso.uid {
        assert!(log.contains(&format!("uid {uid}\n")), "{log}");
    }
    if iso.dev_hidden {
        assert!(
            log.contains("devs fd full null random shm stderr stdin stdout urandom zero\n"),
            "{log}"
        );
    }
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
