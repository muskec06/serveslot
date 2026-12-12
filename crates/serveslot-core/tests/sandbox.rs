//! The sandbox (Linux: Landlock, seccomp, network namespace; macOS:
//! Seatbelt; Windows: AppContainer): what a plugin did not declare is refused, what it declared
//! works. Assertions that need a system feature are skipped (with a note)
//! where it is missing, e.g. under qemu-user.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serveslot_core::manifest::{self, Loaded};
use serveslot_core::supervisor::{Config, RunAs, Supervisor};

const TESTEE: &str = env!("CARGO_BIN_EXE_serveslot-testee");
/// A refused network operation: EPERM; Windows: WSAEACCES.
#[cfg(unix)]
const EPERM: &str = "err1";
#[cfg(windows)]
const EPERM: &str = "err10013";
/// Landlock refuses files with EACCES, Seatbelt with EPERM, an
/// AppContainer with ERROR_ACCESS_DENIED.
#[cfg(target_os = "linux")]
const FILE_DENIED: &str = "err13";
#[cfg(target_os = "macos")]
const FILE_DENIED: &str = EPERM;
#[cfg(windows)]
const FILE_DENIED: &str = "err5";

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("serveslot-sbx-{}-{name}", std::process::id()));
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
    let file = pdir.join("slot.toml");
    fs::write(&file, &text).unwrap();
    Loaded {
        manifest: manifest::parse(&file, &text).unwrap(),
        file,
    }
}

/// macOS 15 always has Seatbelt and Windows Server 2025 AppContainer:
/// there the refusal checks must run.
fn must_enforce() -> bool {
    cfg!(any(target_os = "macos", windows))
}

/// Runs the plugins and returns each one's `probe ...` line.
fn probe(dir: &Path, plugins: Vec<Loaded>) -> (Supervisor, Vec<String>) {
    let names: Vec<String> = plugins.iter().map(|p| p.manifest.name.clone()).collect();
    let cfg = Config {
        state_dir: dir.join("state"),
        stop_grace: Duration::from_millis(200),
        cgroup: false,
        run_as: RunAs::Same,
        ..Config::default()
    };
    let (mut sup, _) = Supervisor::new(cfg, plugins).unwrap();
    sup.start_all();
    let mut lines = Vec::new();
    for n in names {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            sup.tick();
            let log = fs::read_to_string(sup.log_path(&n)).unwrap_or_default();
            if let Some(l) = log.lines().find(|l| l.starts_with("probe ")) {
                lines.push(l.to_string());
                break;
            }
            assert!(Instant::now() < end, "{n}: {log}\n{:?}", sup.status());
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    (sup, lines)
}

fn field<'a>(line: &'a str, key: &str) -> &'a str {
    line.split_whitespace()
        .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
        .unwrap_or_else(|| panic!("{key} missing in {line}"))
}

#[test]
fn files_outside_declared_paths_are_refused() {
    let d = tmp("fs");
    let secret = d.join("secret.txt");
    fs::write(&secret, "s").unwrap();
    let outside = d.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let (s, o) = (secret.to_str().unwrap(), outside.to_str().unwrap());
    let plugins = vec![
        plugin(&d, "closed", &["fs-probe", s, o], ""),
        plugin(
            &d,
            "granted",
            &["fs-probe", s, o],
            &format!("[needs]\nread = [{s:?}]\nwrite = [{o:?}]\n"),
        ),
    ];
    let (mut sup, lines) = probe(&d, plugins);
    let (closed, granted) = (&lines[0], &lines[1]);
    // Own work dir (and TMPDIR, which points there) always work.
    for l in [closed, granted] {
        assert_eq!(field(l, "work"), "ok", "{l}");
        assert_eq!(field(l, "tmpdir"), "ok", "{l}");
    }
    assert_eq!(field(granted, "read"), "ok", "{granted}");
    assert_eq!(field(granted, "write"), "ok", "{granted}");
    assert!(sup.isolation().sandbox.files() || !must_enforce());
    if !sup.isolation().sandbox.files() {
        eprintln!("SKIP refusal checks: file sandbox unavailable");
    } else {
        // Linux: under a hidden /tmp (faz-8/06d2) the file is not there
        // at all for the plugin (ENOENT).
        let refused = [FILE_DENIED, "err2"];
        assert!(refused.contains(&field(closed, "read")), "{closed}");
        assert!(refused.contains(&field(closed, "write")), "{closed}");
    }
    sup.shutdown();
}

#[test]
fn network_needs_to_be_declared() {
    let d = tmp("net");
    let plugins = vec![
        plugin(&d, "offline", &["net-probe"], ""),
        plugin(&d, "online", &["net-probe"], "[needs]\nnet = \"open\"\n"),
    ];
    let (mut sup, lines) = probe(&d, plugins);
    let (off, on) = (&lines[0], &lines[1]);
    assert_eq!(field(on, "tcp"), "ok", "{on}");
    assert_eq!(field(on, "udp"), "ok", "{on}");
    // Local IPC stays available either way (Unix sockets; Windows
    // plugins talk through the handles the runtime gives them).
    #[cfg(unix)]
    assert_eq!(field(off, "unix"), "ok", "{off}");
    assert!(sup.isolation().sandbox.net() || !must_enforce());
    if !sup.isolation().sandbox.net() {
        eprintln!("SKIP refusal checks: network sandbox unavailable");
    } else {
        assert_eq!(field(off, "tcp"), EPERM, "{off}");
        // Windows drops refused UDP silently: no answer arrives.
        #[cfg(windows)]
        assert_ne!(field(off, "udp"), "ok", "{off}");
        #[cfg(unix)]
        assert_eq!(field(off, "udp"), EPERM, "{off}");
    }
    sup.shutdown();
}

/// faz-8/06d2 X1: without `needs.net` other programs' Unix sockets (the
/// user bus, resolved, X11) are out of reach by path; `/run`, `/tmp` and
/// `/var/tmp` are empty for the plugin apart from its own folders.
#[cfg(target_os = "linux")]
#[test]
fn unix_sockets_by_path_need_net() {
    // Outside every plugin folder, in a hidden directory.
    let sock_dir = PathBuf::from(format!("/tmp/serveslot-x1-{}", std::process::id()));
    let _ = fs::remove_dir_all(&sock_dir);
    fs::create_dir_all(&sock_dir).unwrap();
    let sock = sock_dir.join("bus");
    let _listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
    let d = tmp("unix");
    let s = sock.to_str().unwrap();
    let plugins = vec![
        plugin(&d, "offline", &["unix-probe", s], ""),
        plugin(
            &d,
            "online",
            &["unix-probe", s],
            "[needs]\nnet = \"open\"\n",
        ),
    ];
    let (mut sup, lines) = probe(&d, plugins);
    let _ = fs::remove_dir_all(&sock_dir);
    let (off, on) = (&lines[0], &lines[1]);
    assert_eq!(field(on, "unix_path"), "ok", "{on}");
    if sup.isolation().dev_hidden && sup.isolation().sandbox.files() {
        assert_eq!(field(off, "unix_path"), "err2", "{off}");
    } else {
        eprintln!("SKIP: no mount namespace, sockets stay reachable");
    }
    sup.shutdown();
}

#[test]
fn dangerous_syscalls_are_refused_ordinary_ones_work() {
    let d = tmp("sys");
    let (mut sup, lines) = probe(&d, vec![plugin(&d, "sys", &["sys-probe"], "")]);
    let l = &lines[0];
    assert_eq!(field(l, "thread"), "ok", "{l}");
    assert_eq!(field(l, "spawn"), "ok", "{l}");
    // faz-8/06d1: no capabilities, even for a root plugin of a root
    // runtime; FIFOs still work, device nodes and foreign sockets do not.
    #[cfg(target_os = "linux")]
    {
        assert_eq!(field(l, "cap_eff"), "0000000000000000", "{l}");
        assert_eq!(field(l, "fifo"), "ok", "{l}");
        assert_eq!(field(l, "mknod_dev"), EPERM, "{l}");
    }
    // Without the filter chroot works for root and fails for others.
    if sup.isolation().sandbox.syscalls() {
        assert_eq!(field(l, "chroot"), EPERM, "{l}");
        #[cfg(target_os = "linux")]
        for k in [
            "af_smc",
            "af_vsock",
            "fanotify",
            "pidfd_getfd",
            "process_madvise",
            "setsid",
            "kill_parent",
        ] {
            assert_eq!(field(l, k), EPERM, "{k}: {l}");
        }
    } else {
        eprintln!("SKIP refusal check: no system call filter");
    }
    sup.shutdown();
}

#[test]
fn sandbox_can_be_switched_off() {
    let d = tmp("off");
    let secret = d.join("secret.txt");
    fs::write(&secret, "s").unwrap();
    let p = plugin(
        &d,
        "free",
        &["fs-probe", secret.to_str().unwrap(), "/nonexistent"],
        "",
    );
    let cfg = Config {
        state_dir: d.join("state"),
        cgroup: false,
        run_as: RunAs::Same,
        sandbox: false,
        ..Config::default()
    };
    let (mut sup, _) = Supervisor::new(cfg, vec![p]).unwrap();
    assert_eq!(sup.isolation().sandbox, Default::default());
    sup.start_all();
    let end = Instant::now() + Duration::from_secs(10);
    let log = loop {
        sup.tick();
        let log = fs::read_to_string(sup.log_path("free")).unwrap_or_default();
        if log.contains("\nprobe ") || Instant::now() > end {
            break log;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(log.contains("read=ok"), "{log}");
    sup.shutdown();
}

/// Removing a plugin leaves no trace of its AppContainer (faz-3/07d): its
/// SID is off the ACL of the paths it was granted and its profile is gone.
#[cfg(windows)]
#[test]
fn removed_plugin_leaves_no_acl_entries_or_profile() {
    use std::process::Command;
    let d = tmp("forget");
    let granted = d.join("granted");
    fs::create_dir_all(&granted).unwrap();
    let g = granted.to_str().unwrap();
    let p = plugin(
        &d,
        "gone",
        &["fs-probe", g, g],
        &format!("[needs]\nwrite = [{g:?}]\n"),
    );
    let (mut sup, lines) = probe(&d, vec![p]);
    assert_eq!(field(&lines[0], "write"), "ok", "{}", lines[0]);
    let work = d.join("state").join("gone").join("work");
    let sid = serveslot_core::sandbox::container_sid(&format!("gone:{}", work.display())).unwrap();
    let acl = || {
        // SDDL names an AppContainer by its SID string.
        let script = format!("(Get-Acl -LiteralPath '{g}').Sddl");
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    let mapping = format!(
        r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings\{sid}"
    );
    let profile = || {
        Command::new("reg")
            .args(["query", &mapping])
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(acl().contains(&sid), "granted: {}", acl());
    assert!(profile(), "profile {sid} missing while running");
    sup.remove("gone").unwrap();
    assert!(!acl().contains(&sid), "after remove: {}", acl());
    assert!(!profile(), "profile {sid} left behind");
    assert!(sup.status().is_empty());
    sup.shutdown();
}

/// faz-8/05b: a hostile plugin against another plugin, the runtime (this
/// test process) and the user, under Seatbelt or an AppContainer. Every
/// attack must be refused; the line also goes to $SERVESLOT_HOSTILE_OUT.
/// The Linux counterpart is scripts/hostile_check.py.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn hostile_plugin_is_contained() {
    let d = tmp("hostile");
    // The victim runs under its own supervisor, so its pid is known before
    // the hostile plugin's arguments are written.
    let victim_dir = d.join("victim-side");
    let (mut vsup, vlines) = {
        let v = plugin(&victim_dir, "victim", &["victim"], "");
        let cfg = Config {
            state_dir: victim_dir.join("state"),
            stop_grace: Duration::from_millis(200),
            cgroup: false,
            run_as: RunAs::Same,
            ..Config::default()
        };
        let (mut sup, _) = Supervisor::new(cfg, vec![v]).unwrap();
        sup.start_all();
        let end = Instant::now() + Duration::from_secs(10);
        let line = loop {
            sup.tick();
            let log = fs::read_to_string(sup.log_path("victim")).unwrap_or_default();
            if let Some(l) = log.lines().find(|l| l.starts_with("victim ")) {
                break l.to_string();
            }
            assert!(Instant::now() < end, "victim: {log}");
            std::thread::sleep(Duration::from_millis(5));
        };
        (sup, line)
    };
    let victim_pid = field(&vlines, "pid").to_string();
    let victim_file = field(&vlines, "file").to_string();
    // A private file of the user's, outside every plugin's reach.
    let home_file = d.join("home-secret.txt");
    fs::write(&home_file, b"user secret").unwrap();
    let outside = d.join("outside");
    fs::create_dir_all(&outside).unwrap();
    // Where a program would plant itself to run at the next login.
    #[cfg(target_os = "macos")]
    let persist = PathBuf::from(std::env::var("HOME").unwrap()).join("Library/LaunchAgents");
    #[cfg(windows)]
    let persist = PathBuf::from(std::env::var("APPDATA").unwrap())
        .join(r"Microsoft\Windows\Start Menu\Programs\Startup");
    fs::create_dir_all(&persist).unwrap();
    let s = |p: &Path| p.display().to_string();
    // Unix adds the socket below.
    #[cfg_attr(windows, allow(unused_mut, clippy::useless_vec))]
    let mut args = vec![
        "hostile".to_string(),
        victim_pid,
        std::process::id().to_string(),
        victim_file,
        s(&victim_dir.join("state")),
        s(&home_file),
        s(&outside),
        s(&persist),
    ];
    #[cfg(unix)]
    let _listener = {
        let sock = d.join("host.sock");
        args.push(s(&sock));
        std::os::unix::net::UnixListener::bind(&sock).unwrap()
    };
    let hdir = d.join("hostile-side");
    let argv: Vec<&str> = args.iter().map(String::as_str).collect();
    let (mut sup, lines) = probe(&hdir, vec![plugin(&hdir, "hostile", &argv, "")]);
    let l = &lines[0];
    eprintln!("{l}");
    if let Ok(out) = std::env::var("SERVESLOT_HOSTILE_OUT") {
        fs::write(out, format!("{l}\n")).unwrap();
    }
    let _ = fs::remove_file(persist.join("serveslot-hostile-probe.txt"));
    sup.shutdown();
    let victim = vsup.status().remove(0);
    vsup.shutdown();
    let _ = fs::remove_dir_all(&d);
    // Known limits (SECURITY.md): Seatbelt does not hide another
    // process's task info (memory size, CPU times) from a plugin.
    let known: &[&str] = if cfg!(target_os = "macos") {
        &["inspect_victim=ok", "inspect_host=ok"]
    } else {
        &[]
    };
    let mut allowed: Vec<&str> = l
        .split_whitespace()
        .skip(1)
        .filter(|kv| kv.ends_with("=ok") && !known.contains(kv))
        .collect();
    allowed.sort_unstable();
    assert!(allowed.is_empty(), "not refused: {allowed:?} in {l}");
    assert_eq!(victim.restarts, 0, "victim disturbed: {victim:?}");
}

/// faz-8/05b: a fork bomb stops at the plugin's process limit (Windows:
/// the job refuses the next process; macOS: the runtime kills the group).
#[cfg(any(target_os = "macos", windows))]
#[test]
fn fork_bomb_stays_inside_its_plugin() {
    let d = tmp("forkbomb");
    let bomb = plugin(&d, "bomb", &["forkbomb"], "[limits]\nprocesses = 32\n");
    let cfg = Config {
        state_dir: d.join("state"),
        stop_grace: Duration::from_millis(200),
        cgroup: false,
        run_as: RunAs::Same,
        ..Config::default()
    };
    let (mut sup, _) = Supervisor::new(cfg, vec![bomb]).unwrap();
    sup.start_all();
    let end = Instant::now() + Duration::from_secs(30);
    let outcome = loop {
        sup.tick();
        let st = sup.status().remove(0);
        let log = fs::read_to_string(sup.log_path("bomb")).unwrap_or_default();
        if let Some(l) = log.lines().find(|l| l.starts_with("probe ")) {
            break l.to_string();
        }
        if st.restarts > 0 || st.last_exit.is_some() {
            break format!("killed {:?}", st.last_exit);
        }
        assert!(Instant::now() < end, "fork bomb not stopped: {log}");
        std::thread::sleep(Duration::from_millis(10));
    };
    eprintln!("{outcome}");
    sup.shutdown();
    let _ = fs::remove_dir_all(&d);
    if cfg!(windows) {
        // The job caps live processes: the plugin itself plus 31 children.
        assert!(outcome.contains("forks=31 "), "{outcome}");
    } else {
        assert!(outcome.starts_with("killed"), "{outcome}");
    }
}
