//! `keygen`, `pack`, `inspect`, `unpack`, `install`, `sign-sums`,
//! `verify-sums`: thin wrappers over the
//! the core's package, signing and install code (faz-1/06a) with
//! Serveslot's default folders. Rollback of a bad plugin version is done by
//! the running daemon (`Supervisor::sync_installed`, see `crate::run`).

use std::io::Read;
use std::path::{Path, PathBuf};

use serveslot_core::package;
use serveslot_core::sha256::{self, Sha256};
use serveslot_core::sign::{self, Signer, Trust};

/// Where `install` puts slots unless `--root` says otherwise; `serveslotd
/// run` is pointed at the same folder by packaging/serveslotd.service.
#[cfg(unix)]
pub const DEFAULT_ROOT: &str = "/var/lib/serveslot/slots";
#[cfg(windows)]
pub const DEFAULT_ROOT: &str = r"C:\ProgramData\Serveslot\slots";
/// Public keys trusted by `install` / `unpack` unless `--trust` says otherwise.
#[cfg(unix)]
pub const DEFAULT_TRUST_DIR: &str = "/etc/serveslot/trusted";
#[cfg(windows)]
pub const DEFAULT_TRUST_DIR: &str = r"C:\ProgramData\Serveslot\trusted";

pub const USAGE: &str = "       serveslotd keygen <name> [--comment <text>] [--allow <pattern>]...   (writes <name>.key and <name>.pub; --allow limits what the key signs: a plugin name, a prefix ending in *, * for every plugin, serveslotd for the runtime)\n       serveslotd pack <plugin-folder> -o <file.slot> [--bin <executable>]... [--sign <name.key>]\n       serveslotd inspect <file.slot>\n       serveslotd unpack <file.slot> <new-folder> [--arch <arch>] [--trust <dir> | --allow-unsigned]\n       serveslotd install <file.slot> [--root <slots-folder>] [--trust <dir> | --allow-unsigned] [--allow-downgrade]\n       serveslotd uninstall <name> [--root <slots-folder>]   (a running serveslotd stops the plugin and deletes the slot)\n       serveslotd sign-sums <SHA256SUMS> --sign <name.key>   (writes <SHA256SUMS>.sig)\n       serveslotd verify-sums <SHA256SUMS> [--trust <dir>]   (checks <SHA256SUMS>.sig and the listed files present next to it)";

/// Runs one package command (`args[0]` is its name). `None`: bad usage;
/// otherwise the text to print or the error.
pub fn command(args: &[String]) -> Option<Result<String, String>> {
    let mut pos = Vec::new();
    let (mut out, mut arch, mut bins) = (None, None, Vec::new());
    let (mut key, mut trust_dir, mut allow_unsigned, mut comment) = (None, None, false, None);
    let mut root: Option<PathBuf> = None;
    let mut allow_downgrade = false;
    let mut allow = Vec::new();
    let mut it = args.get(1..)?.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned();
        match a.as_str() {
            "-o" => out = Some(PathBuf::from(value()?)),
            "--arch" => arch = Some(value()?),
            "--bin" => bins.push(PathBuf::from(value()?)),
            "--sign" => key = Some(PathBuf::from(value()?)),
            "--trust" => trust_dir = Some(PathBuf::from(value()?)),
            "--allow-unsigned" => allow_unsigned = true,
            "--allow-downgrade" => allow_downgrade = true,
            "--comment" => comment = Some(value()?),
            "--allow" => allow.push(value()?),
            "--root" => root = Some(PathBuf::from(value()?)),
            s if s.starts_with('-') => return None,
            _ => pos.push(PathBuf::from(a)),
        }
    }
    if allow_unsigned && trust_dir.is_some() {
        return None;
    }
    let trust = || {
        if allow_unsigned {
            Ok(Trust::AllowUnsigned)
        } else {
            Trust::from_dir(
                trust_dir
                    .as_deref()
                    .unwrap_or(&crate::paths::defaults().trust),
            )
        }
    };
    Some(match (args[0].as_str(), pos.as_slice(), out) {
        ("keygen", [base], None) => {
            sign::keygen_allowing(base, comment.as_deref().unwrap_or(""), &allow).map(|(k, p)| {
                format!(
                    "secret key {} (keep private)\npublic key {} (copy to {DEFAULT_TRUST_DIR}/ on servers)",
                    k.display(),
                    p.display()
                )
            })
        }
        ("pack", [dir], Some(out)) => key
            .as_deref()
            .map(Signer::load)
            .transpose()
            .and_then(|s| package::pack(dir, &bins, &out, s.as_ref()))
            .map(|p| format!("{}wrote {}", package::describe(&p), out.display())),
        ("sign-sums", [sums], None) => key
            .as_deref()
            .ok_or("--sign <name.key> is required".to_string())
            .and_then(Signer::load)
            .and_then(|s| sign_sums(sums, &s)),
        ("verify-sums", [sums], None) if !allow_unsigned => trust().and_then(|t| verify_sums(sums, &t)),
        ("inspect", [file], None) => package::inspect(file).map(|p| package::describe(&p)),
        ("install", [file], None) => trust().and_then(|t| {
            let root = root.unwrap_or_else(|| crate::paths::defaults().slots);
            serveslot_core::install::install_with(
                file,
                &root,
                &t,
                serveslot_core::install::Policy { allow_downgrade },
            ).map(|i| {
                format!(
                    "{} {} installed into {} ({}, signed: {}){}",
                    i.name,
                    i.version,
                    root.display(),
                    i.arch.as_deref().unwrap_or("already unpacked"),
                    i.signer,
                    i.previous
                        .map(|p| format!("; previous {p}"))
                        .unwrap_or_default()
                )
            })
        }),
        ("uninstall", [name], None) => {
            let root = root.unwrap_or_else(|| crate::paths::defaults().slots);
            serveslot_core::install::mark_removed(&root, &name.to_string_lossy()).map(|slot| {
                format!(
                    "{} marked for removal; a running serveslotd stops it and deletes the folder",
                    slot.display()
                )
            })
        }
        ("unpack", [file, dest], None) => trust()
            .and_then(|t| package::extract(file, dest, arch.as_deref(), &t))
            .map(|(p, a, by)| {
                format!(
                    "{} {} ({a}, signed: {by}) -> {}",
                    p.manifest.name,
                    p.manifest.version,
                    dest.display()
                )
            }),
        _ => return None,
    })
}

fn sig_path(sums: &Path) -> PathBuf {
    let mut p = sums.as_os_str().to_owned();
    p.push(".sig");
    PathBuf::from(p)
}

fn read(p: &Path) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
}

/// Signs a release's SHA256SUMS file into `<file>.sig` (faz-4/03b).
fn sign_sums(sums: &Path, signer: &Signer) -> Result<String, String> {
    let text = read(sums)?;
    let out = sig_path(sums);
    serveslot_core::osutil::write_replace(&out, signer.sign_release(&text).as_bytes(), 0o644)
        .map_err(|e| format!("{}: {e}", out.display()))?;
    Ok(format!(
        "wrote {} (key {})",
        out.display(),
        sign::key_id(&signer.public())
    ))
}

/// Checks `<file>.sig` against the trusted keys, then the hash of every
/// listed file that sits next to SHA256SUMS (a download may hold only some).
fn verify_sums(sums: &Path, trust: &Trust) -> Result<String, String> {
    let text = read(sums)?;
    let by = sign::verify_release(&text, &read(&sig_path(sums))?, trust)?;
    let dir = sums.parent().unwrap_or(Path::new("."));
    let mut checked = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (want, name) = line
            .split_once("  ")
            .or_else(|| line.split_once(" *"))
            .ok_or(format!("bad line in {}: {line:?}", sums.display()))?;
        if name.contains('/') || name.contains('\\') || name.starts_with('.') {
            return Err(format!("{}: refusing path {name:?}", sums.display()));
        }
        let p = dir.join(name);
        if !p.exists() {
            continue;
        }
        let mut f = std::fs::File::open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let mut h = Sha256::default();
        let mut buf = vec![0u8; 1 << 16];
        loop {
            let n = f
                .read(&mut buf)
                .map_err(|e| format!("{}: {e}", p.display()))?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        if sha256::hex(&h.finish()) != want.to_ascii_lowercase() {
            return Err(format!("{name}: checksum does not match"));
        }
        checked.push(name.to_string());
    }
    if checked.is_empty() {
        return Err(format!(
            "none of the files in {} are next to it",
            sums.display()
        ));
    }
    Ok(format!("ok {} (signed: {by})", checked.join(", ")))
}
