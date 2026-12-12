//! faz-8/06a: hostile packages and update-path attacks against
//! `install::install` (docs/THREAT_MODEL.md B7/B8). Every refused package
//! must leave the slot root untouched.

use std::fs;
use std::path::{Path, PathBuf};

use serveslot_core::install::{self, Policy, CURRENT};
use serveslot_core::sign::{self, Signer, Trust};
use serveslot_core::{package, sha256};

struct Env {
    dir: PathBuf,
    signer: Signer,
    trust: Trust,
}

fn env(name: &str) -> Env {
    let dir = std::env::temp_dir().join(format!("serveslot-pkgatk-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("trusted")).unwrap();
    let (key, _) = sign::keygen(&dir.join("trusted/dev"), "dev").unwrap();
    Env {
        signer: Signer::load(&key).unwrap(),
        trust: Trust::from_dir(&dir.join("trusted")).unwrap(),
        dir,
    }
}

impl Env {
    /// A signed package of plugin `meter` at `version` (a script: arch any).
    fn package(&self, version: &str, signer: Option<&Signer>) -> PathBuf {
        let src = self.dir.join(format!("src-{version}"));
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("slot.toml"),
            format!("name = \"meter\"\nversion = {version:?}\nexec = \"run.sh\"\n"),
        )
        .unwrap();
        fs::write(src.join("run.sh"), format!("#!/bin/sh\necho {version}\n")).unwrap();
        let out = self.dir.join(format!("meter-{version}.slot"));
        package::pack(&src, &[], &out, signer).unwrap();
        out
    }

    fn root(&self) -> PathBuf {
        self.dir.join("slots")
    }

    fn current(&self) -> Option<String> {
        install::read_link(&self.root().join("meter"), CURRENT)
    }
}

#[test]
fn older_versions_are_refused_unless_allowed() {
    let e = env("downgrade");
    let (v12, v11, v13) = (
        e.package("1.2.0", Some(&e.signer)),
        e.package("1.1.0", Some(&e.signer)),
        e.package("1.3.0", Some(&e.signer)),
    );
    install::install(&v12, &e.root(), &e.trust).unwrap();
    // The same version again (same content) is a reinstall, not a downgrade.
    install::install(&v12, &e.root(), &e.trust).unwrap();

    let err = install::install(&v11, &e.root(), &e.trust).unwrap_err();
    assert!(err.contains("downgrade"), "{err}");
    assert_eq!(e.current().as_deref(), Some("1.2.0"));

    // After an upgrade, the old signed package (still `previous`) is
    // refused too: replaying it would bring back what 1.3.0 fixed.
    install::install(&v13, &e.root(), &e.trust).unwrap();
    let err = install::install(&v12, &e.root(), &e.trust).unwrap_err();
    assert!(err.contains("downgrade"), "{err}");
    assert_eq!(e.current().as_deref(), Some("1.3.0"));

    // An administrator can still go back on purpose.
    let policy = Policy {
        allow_downgrade: true,
    };
    install::install_with(&v11, &e.root(), &e.trust, policy).unwrap();
    assert_eq!(e.current().as_deref(), Some("1.1.0"));
    let _ = fs::remove_dir_all(&e.dir);
}

#[test]
fn unsigned_wrong_key_and_tampered_packages_are_refused() {
    let e = env("trust");
    let other = Signer::from_seed([7; 32]);
    let cases = [
        ("unsigned", e.package("1.0.0", None), "not signed"),
        ("wrong key", e.package("1.0.1", Some(&other)), ""),
    ];
    for (what, pkg, want) in cases {
        let err = install::install(&pkg, &e.root(), &e.trust).unwrap_err();
        assert!(err.contains(want), "{what}: {err}");
        assert!(!e.root().exists(), "{what}: wrote {}", e.root().display());
    }
    // One byte of the script changed after signing.
    let pkg = e.package("1.0.2", Some(&e.signer));
    let mut bytes = fs::read(&pkg).unwrap();
    let at = bytes
        .windows(9)
        .position(|w| w == b"echo 1.0.")
        .expect("script in package");
    bytes[at] = b'E';
    fs::write(&pkg, bytes).unwrap();
    let err = install::install(&pkg, &e.root(), &e.trust).unwrap_err();
    assert!(err.to_lowercase().contains("sha256"), "tampered: {err}");
    assert!(!e.root().exists());
    let _ = fs::remove_dir_all(&e.dir);
}

/// One ustar header: `kind` is the type flag, `size` may claim more than
/// follows.
fn header(name: &str, kind: u8, link: &str, size: u64) -> [u8; 512] {
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name.as_bytes());
    h[100..108].copy_from_slice(b"0000644\0");
    h[108..116].copy_from_slice(b"0000000\0");
    h[116..124].copy_from_slice(b"0000000\0");
    h[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
    h[136..148].copy_from_slice(b"00000000000\0");
    h[156] = kind;
    h[157..157 + link.len()].copy_from_slice(link.as_bytes());
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[148..156].copy_from_slice(b"        ");
    let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    h
}

/// One crafted member: name, ustar type flag, link target, data.
type Member<'a> = (&'a str, u8, &'a str, Vec<u8>);

/// A tar of `(name, kind, link, data)` members, `data` padded to blocks,
/// with a matching SHA256SUMS last: each package is refused for its own
/// flaw, not for a missing checksum list.
fn tar(path: &Path, members: &[Member<'_>]) {
    let mut out = Vec::new();
    let mut sums = String::new();
    let put = |out: &mut Vec<u8>, name: &str, kind: u8, link: &str, data: &[u8]| {
        out.extend_from_slice(&header(name, kind, link, data.len() as u64));
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    };
    let mut listed: Vec<(&str, String)> = Vec::new();
    for (name, kind, link, data) in members {
        put(&mut out, name, *kind, link, data);
        listed.push((name, sha256::hex(&sha256::digest(data))));
    }
    listed.sort();
    for (n, h) in listed {
        sums.push_str(&format!("{h}  {n}\n"));
    }
    put(&mut out, "SHA256SUMS", b'0', "", sums.as_bytes());
    out.resize(out.len() + 1024, 0);
    fs::write(path, out).unwrap();
}

#[test]
fn hostile_archives_are_refused_before_anything_is_written() {
    let e = env("archives");
    let manifest = b"name = \"meter\"\nversion = \"1\"\nexec = \"run.sh\"\n".to_vec();
    let script = b"#!/bin/sh\n".to_vec();
    let with = |extra: Member<'static>| {
        vec![
            ("slot.toml", b'0', "", manifest.clone()),
            ("bin/any/run.sh", b'0', "", script.clone()),
            extra,
        ]
    };
    let cases: Vec<(&str, Vec<Member<'_>>, &str)> = vec![
        (
            "dotdot",
            with(("data/../../evil", b'0', "", b"x".to_vec())),
            "path",
        ),
        (
            "absolute",
            with(("/tmp/evil", b'0', "", b"x".to_vec())),
            "path",
        ),
        (
            "backslash",
            with(("data/..\\evil", b'0', "", b"x".to_vec())),
            "path",
        ),
        (
            "symlink",
            with(("data/passwd", b'2', "/etc/passwd", vec![])),
            "type",
        ),
        (
            "hardlink",
            with(("data/passwd", b'1', "/etc/passwd", vec![])),
            "type",
        ),
        ("directory", with(("data/d", b'5', "", vec![])), "type"),
        ("fifo", with(("data/p", b'6', "", vec![])), "type"),
        (
            "huge manifest",
            vec![("slot.toml", b'0', "", vec![b'#'; 1 << 20])],
            "exceeds",
        ),
        (
            "unknown member",
            with(("evil.sh", b'0', "", b"x".to_vec())),
            "unexpected",
        ),
        (
            "duplicate member",
            with(("slot.toml", b'0', "", manifest.clone())),
            "duplicate",
        ),
    ];
    for (what, members, want) in cases {
        let pkg = e.dir.join(format!("{}.slot", what.replace(' ', "-")));
        tar(&pkg, &members);
        let err = install::install(&pkg, &e.root(), &Trust::AllowUnsigned).unwrap_err();
        eprintln!("refused {what}: {err}");
        assert!(err.contains(want), "{what}: {err}");
        assert!(!e.root().exists(), "{what}: wrote into the slot root");
    }

    // Sizes claimed in headers: refused from the header, without reading
    // (or allocating) the claimed bytes.
    let mut claims = Vec::new();
    claims.extend_from_slice(&header("bin/any/run.sh", b'0', "", 0o77_777_777_777));
    claims.resize(claims.len() + 1024, 0);
    let pkg = e.dir.join("bomb.slot");
    fs::write(&pkg, &claims).unwrap();
    let err = install::install(&pkg, &e.root(), &Trust::AllowUnsigned).unwrap_err();
    assert!(err.contains("exceeds"), "size claim: {err}");

    // More members than allowed.
    let mut many = Vec::new();
    for i in 0..=package::MAX_MEMBERS {
        many.extend_from_slice(&header(&format!("data/f{i}"), b'0', "", 0));
    }
    many.resize(many.len() + 1024, 0);
    let pkg = e.dir.join("many.slot");
    fs::write(&pkg, &many).unwrap();
    let err = install::install(&pkg, &e.root(), &Trust::AllowUnsigned).unwrap_err();
    assert!(err.contains("too many"), "members: {err}");
    assert!(!e.root().exists());

    // The same harness with honest members installs: the flaws above, not
    // the hand-made archive, are what is refused.
    let pkg = e.dir.join("honest.slot");
    tar(
        &pkg,
        &[
            ("slot.toml", b'0', "", manifest.clone()),
            ("bin/any/run.sh", b'0', "", script.clone()),
        ],
    );
    install::install(&pkg, &e.root(), &Trust::AllowUnsigned).unwrap();
    let _ = fs::remove_dir_all(&e.dir);
}

impl Env {
    /// A signed package of plugin `name` 1.0.0 with `extra` manifest text.
    fn package_of(&self, name: &str, extra: &str) -> PathBuf {
        let src = self.dir.join(format!("src-{name}"));
        fs::create_dir_all(&src).unwrap();
        fs::write(
            src.join("slot.toml"),
            format!("name = {name:?}\nversion = \"1.0.0\"\nexec = \"run.sh\"\n{extra}"),
        )
        .unwrap();
        fs::write(src.join("run.sh"), "#!/bin/sh\n").unwrap();
        let out = self.dir.join(format!("{name}.slot"));
        package::pack(&src, &[], &out, Some(&self.signer)).unwrap();
        out
    }
}

/// faz-8/06e P3: what the daemon would refuse is refused at install, so a
/// bad package cannot be installed next to working slots.
#[test]
fn packages_the_daemon_would_refuse_are_not_installed() {
    let e = env("validate");
    let publish = "[[publish]]\ntopic = \"t\"\nrecord_size = 64\n";
    install::install(&e.package_of("a", publish), &e.root(), &e.trust).unwrap();
    // A second publisher of the same topic.
    let err = install::install(&e.package_of("b", publish), &e.root(), &e.trust).unwrap_err();
    assert!(err.contains("already claimed"), "{err}");
    assert!(!e.root().join("b").exists());
    // Invalid on its own.
    let err = install::install(
        &e.package_of("c", "[limits]\nprocesses = 0\n"),
        &e.root(),
        &e.trust,
    )
    .unwrap_err();
    assert!(err.contains("limits.processes"), "{err}");
    // A slot does not conflict with its own older version.
    install::install(&e.package_of("a", publish), &e.root(), &e.trust).unwrap();
    let _ = fs::remove_dir_all(&e.dir);
}

/// faz-8/06e P6: a member that differs from the signed sums is refused
/// before it is written (here: the package file changes between inspect
/// and extract, simulated by extracting a package against the sums of
/// another build).
#[test]
fn members_are_checked_before_they_are_written() {
    let e = env("p6");
    let a = e.package("1.0.0", Some(&e.signer));
    let pkg = package::inspect(&a).unwrap();
    // Swap the file for another signed build of the same version.
    fs::write(e.dir.join("src-1.0.0/run.sh"), "#!/bin/sh\necho other\n").unwrap();
    package::pack(&e.dir.join("src-1.0.0"), &[], &a, Some(&e.signer)).unwrap();
    let dest = e.dir.join("out");
    let err = package::extract_checked(&a, &dest, &pkg).unwrap_err();
    assert!(err.contains("not as signed"), "{err}");
    assert!(!dest.exists(), "nothing may stay behind");
    let _ = fs::remove_dir_all(&e.dir);
}
