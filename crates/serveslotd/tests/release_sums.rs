//! `serveslotd sign-sums` / `verify-sums` on a release download (faz-4/03b).

use std::fs;
use std::path::Path;
use std::process::Command;

fn run(dir: &Path, args: &[&str]) -> (bool, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_serveslotd"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        o.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

#[test]
fn signed_checksums_catch_changed_files_and_untrusted_keys() {
    let d = std::env::temp_dir().join(format!("serveslot-relsums-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(d.join("trust")).unwrap();
    fs::create_dir_all(d.join("other")).unwrap();
    fs::write(d.join("a.deb"), b"deb").unwrap();
    fs::write(d.join("b.rpm"), b"rpm").unwrap();
    let h = |b: &[u8]| serveslot_core::sha256::hex(&serveslot_core::sha256::digest(b));
    fs::write(
        d.join("SHA256SUMS"),
        format!("{}  a.deb\n{}  b.rpm\n", h(b"deb"), h(b"rpm")),
    )
    .unwrap();
    assert!(run(&d, &["keygen", "trust/rel", "--allow", "serveslotd"]).0);
    assert!(run(&d, &["keygen", "other/x"]).0);
    let (ok, out) = run(&d, &["sign-sums", "SHA256SUMS", "--sign", "trust/rel.key"]);
    assert!(ok, "{out}");
    let (ok, out) = run(&d, &["verify-sums", "SHA256SUMS", "--trust", "trust"]);
    assert!(ok && out.contains("a.deb, b.rpm"), "{out}");
    // A download with only one of the files still checks that one.
    fs::remove_file(d.join("b.rpm")).unwrap();
    let (ok, out) = run(&d, &["verify-sums", "SHA256SUMS", "--trust", "trust"]);
    assert!(ok && !out.contains("b.rpm"), "{out}");
    // Changed file, untrusted signer, edited sums, unsigned opt-out refused.
    fs::write(d.join("a.deb"), b"deB").unwrap();
    let (ok, out) = run(&d, &["verify-sums", "SHA256SUMS", "--trust", "trust"]);
    assert!(!ok && out.contains("does not match"), "{out}");
    fs::write(d.join("a.deb"), b"deb").unwrap();
    let (ok, out) = run(&d, &["verify-sums", "SHA256SUMS", "--trust", "other"]);
    assert!(!ok && out.contains("trusted"), "{out}");
    assert!(!run(&d, &["verify-sums", "SHA256SUMS", "--allow-unsigned"]).0);
    let sums = fs::read_to_string(d.join("SHA256SUMS")).unwrap();
    fs::write(d.join("SHA256SUMS"), sums.replace("a.deb", "a.deB")).unwrap();
    assert!(!run(&d, &["verify-sums", "SHA256SUMS", "--trust", "trust"]).0);
    let _ = fs::remove_dir_all(&d);
}
