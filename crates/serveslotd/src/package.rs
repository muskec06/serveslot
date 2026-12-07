//! `keygen`, `pack`, `inspect`, `unpack`, `install`: thin wrappers over the
//! the core's package, signing and install code (faz-1/06a) with
//! Serveslot's default folders. Rollback of a bad plugin version is done by
//! the running daemon (`Supervisor::sync_installed`, see `crate::run`).

use std::path::PathBuf;

use serveslot_core::package;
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

pub const USAGE: &str = "       serveslotd keygen <name> [--comment <text>]   (writes <name>.key and <name>.pub)\n       serveslotd pack <plugin-folder> -o <file.slot> [--bin <executable>]... [--sign <name.key>]\n       serveslotd inspect <file.slot>\n       serveslotd unpack <file.slot> <new-folder> [--arch <arch>] [--trust <dir> | --allow-unsigned]\n       serveslotd install <file.slot> [--root <slots-folder>] [--trust <dir> | --allow-unsigned]\n       serveslotd uninstall <name> [--root <slots-folder>]   (a running serveslotd stops the plugin and deletes the slot)";

/// Runs one package command (`args[0]` is its name). `None`: bad usage;
/// otherwise the text to print or the error.
pub fn command(args: &[String]) -> Option<Result<String, String>> {
    let mut pos = Vec::new();
    let (mut out, mut arch, mut bins) = (None, None, Vec::new());
    let (mut key, mut trust_dir, mut allow_unsigned, mut comment) = (None, None, false, None);
    let mut root: Option<PathBuf> = None;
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
            "--comment" => comment = Some(value()?),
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
                    .unwrap_or_else(|| DEFAULT_TRUST_DIR.as_ref()),
            )
        }
    };
    Some(match (args[0].as_str(), pos.as_slice(), out) {
        ("keygen", [base], None) => {
            sign::keygen(base, comment.as_deref().unwrap_or("")).map(|(k, p)| {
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
        ("inspect", [file], None) => package::inspect(file).map(|p| package::describe(&p)),
        ("install", [file], None) => trust().and_then(|t| {
            let root = root.unwrap_or_else(|| PathBuf::from(DEFAULT_ROOT));
            serveslot_core::install::install(file, &root, &t).map(|i| {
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
            let root = root.unwrap_or_else(|| PathBuf::from(DEFAULT_ROOT));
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
