//! Atomic install of `.slot` packages into versioned folders (faz-2/03).
//!
//! Layout under the slot root (default /var/lib/serveslot/slots):
//!
//! ```text
//! <root>/<name>/.serveslot-slot      marker: this folder is managed here
//! <root>/<name>/<version>/          unpacked package (+ .serveslot-sums)
//! <root>/<name>/current -> <version>
//! <root>/<name>/previous -> <version>   (the one before; for rollback)
//! ```
//!
//! A version folder appears only by `rename(2)` of a fully written and
//! fsynced temporary folder, and links change only by renaming a new link
//! over the old one, so after a crash at any point a slot is on the old or
//! the new version, never in between. [`recover`] removes leftovers
//! (temporary folders, half-made links, a first install that never got its
//! `current`) and old versions: only `current` and `previous` are kept.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::package;
use crate::sign::{self, Trust};

pub const DEFAULT_ROOT: &str = "/var/lib/serveslot/slots";
pub const CURRENT: &str = "current";
pub const PREVIOUS: &str = "previous";
const MARKER: &str = ".serveslot-slot";
/// The installed package's SHA256SUMS, to tell a reinstall from a clash.
const SUMS_FILE: &str = ".serveslot-sums";
const TMP_PREFIX: &str = ".tmp-";
const NEW_SUFFIX: &str = ".new";

/// Result of an install.
#[derive(Debug)]
pub struct Installed {
    pub name: String,
    pub version: String,
    /// Architecture unpacked; `None` when the version was already there.
    pub arch: Option<String>,
    pub signer: String,
    /// The version `current` pointed to before, if any.
    pub previous: Option<String>,
}

/// Test hook: with `SERVESLOT_INSTALL_CRASH=<step>` the process SIGKILLs
/// itself at that step, to test that every step is crash safe.
fn crash_point(step: &str) {
    if std::env::var_os("SERVESLOT_INSTALL_CRASH").is_some_and(|s| s == step) {
        crate::osutil::crash_now();
    }
}

fn err(p: &Path, e: impl std::fmt::Display) -> String {
    format!("{}: {e}", p.display())
}

fn sync_dir(dir: &Path) -> Result<(), String> {
    crate::osutil::sync_dir(dir).map_err(|e| err(dir, e))
}

/// fsyncs every folder below and including `dir` (files are synced when
/// written), so the entries exist on disk before the folder is renamed.
fn sync_tree(dir: &Path) -> Result<(), String> {
    for e in fs::read_dir(dir).map_err(|e| err(dir, e))? {
        let e = e.map_err(|e| err(dir, e))?;
        if e.file_type().map_err(|e| err(dir, e))?.is_dir() {
            sync_tree(&e.path())?;
        }
    }
    sync_dir(dir)
}

/// A name or version used as a folder name: letters, digits, `.`, `+`,
/// `-`, `_`, not starting with `.`, and none of the slot's own file names
/// (faz-8/06b: a version `removed` would mark the slot for deletion, one
/// ending in `.new` would break recovery).
fn check_component(what: &str, s: &str) -> Result<(), String> {
    let reserved = [CURRENT, PREVIOUS, REMOVED, STATUS_FILE, "trial"];
    if s.is_empty()
        || s.starts_with('.')
        || s.ends_with(NEW_SUFFIX)
        || !s
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_'))
        || reserved.contains(&s)
        || s.len() > 128
    {
        return Err(format!("{what} {s:?} cannot be used as a folder name"));
    }
    Ok(())
}

/// The version a slot pointer (`current`, `previous`) of `dir` names.
pub fn read_link(dir: &Path, name: &str) -> Option<String> {
    crate::osutil::read_pointer(&dir.join(name))
}

/// Points `dir/name` at `target` atomically: a new link, renamed over.
fn swap_link(dir: &Path, name: &str, target: &str) -> Result<(), String> {
    let tmp = dir.join(format!("{name}{NEW_SUFFIX}"));
    let _ = fs::remove_file(&tmp);
    crate::osutil::write_pointer(target, &tmp).map_err(|e| err(&tmp, e))?;
    crate::osutil::rename(&tmp, &dir.join(name)).map_err(|e| err(&tmp, e))?;
    sync_dir(dir)
}

/// Orders two versions (faz-8/06a): dot/dash separated parts, numeric
/// parts as numbers, others as text, a missing part lowest; a pre-release
/// (`1.2.0-rc1`, the part after the first `-`) is below its release.
/// Build metadata after `+` is ignored.
pub fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    fn split(v: &str) -> (&str, Option<&str>) {
        let v = v.split('+').next().unwrap_or(v);
        match v.split_once('-') {
            Some((r, pre)) => (r, Some(pre)),
            None => (v, None),
        }
    }
    fn parts(a: &str, b: &str) -> Ordering {
        let (mut x, mut y) = (a.split(['.', '-']), b.split(['.', '-']));
        loop {
            return match (x.next(), y.next()) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Less,
                (Some(_), None) => Ordering::Greater,
                (Some(p), Some(q)) => {
                    let o = match (p.parse::<u64>(), q.parse::<u64>()) {
                        (Ok(m), Ok(n)) => m.cmp(&n),
                        (Ok(_), Err(_)) => Ordering::Less,
                        (Err(_), Ok(_)) => Ordering::Greater,
                        (Err(_), Err(_)) => p.cmp(q),
                    };
                    if o == Ordering::Equal {
                        continue;
                    }
                    o
                }
            };
        }
    }
    let ((ra, pa), (rb, pb)) = (split(a), split(b));
    parts(ra, rb).then_with(|| match (pa, pb) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(p), Some(q)) => parts(p, q),
    })
}

/// What [`install_with`] accepts beyond a valid, trusted package.
#[derive(Debug, Clone, Copy, Default)]
pub struct Policy {
    /// Install a version older than `current` (refused by default: an old
    /// signed package may carry a fixed vulnerability).
    pub allow_downgrade: bool,
}

/// Installs the package at `pkg` under `root` and points `current` at it.
/// The signature is checked against `trust` before anything is written.
/// Installing the version that is already there with the same content
/// only moves the links; with other content it is refused. A version
/// older than `current` is refused ([`install_with`] can allow it).
pub fn install(pkg: &Path, root: &Path, trust: &Trust) -> Result<Installed, String> {
    install_with(pkg, root, trust, Policy::default())
}

/// [`install`] with a [`Policy`].
pub fn install_with(
    pkg: &Path,
    root: &Path,
    trust: &Trust,
    policy: Policy,
) -> Result<Installed, String> {
    let p = package::inspect(pkg)?;
    let signer = sign::verify(&p.sums, p.signature.as_deref(), trust, &p.manifest.name)?;
    let (name, version) = (p.manifest.name.clone(), p.manifest.version.clone());
    check_component("name", &name)?;
    check_component("version", &version)?;
    check_against_installed(root, &p.manifest)?;
    fs::create_dir_all(root).map_err(|e| err(root, e))?;
    let dir = root.join(&name);
    if !dir.exists() {
        fs::create_dir(&dir).map_err(|e| err(&dir, e))?;
        File::create(dir.join(MARKER))
            .and_then(|f| f.sync_all())
            .map_err(|e| err(&dir, e))?;
        sync_dir(&dir)?;
        sync_dir(root)?;
    } else if !dir.join(MARKER).is_file() {
        // A crash right after creating the folder leaves it empty.
        let empty = fs::read_dir(&dir)
            .map_err(|e| err(&dir, e))?
            .next()
            .is_none();
        if empty {
            File::create(dir.join(MARKER))
                .and_then(|f| f.sync_all())
                .map_err(|e| err(&dir, e))?;
            sync_dir(&dir)?;
        } else {
            return Err(format!(
                "{} exists and is not an installed slot",
                dir.display()
            ));
        }
    }
    // Held to the end: no rollback or second install changes this slot
    // meanwhile (faz-8/06e P7).
    let _lock = lock_slot(&dir)?;
    if !policy.allow_downgrade {
        if let Some(cur) = read_link(&dir, CURRENT) {
            if version_cmp(&version, &cur).is_lt() {
                return Err(format!(
                    "{name} {version} is older than the installed {cur}; refused (downgrade)"
                ));
            }
        }
    }
    recover_slot(&dir)?;

    let vdir = dir.join(&version);
    let mut arch = None;
    if vdir.exists() {
        let have = fs::read_to_string(vdir.join(SUMS_FILE)).unwrap_or_default();
        if have != p.sums {
            return Err(format!(
                "{name} {version} is already installed with other content; give the new build a new version"
            ));
        }
    } else {
        let tmp = dir.join(format!("{TMP_PREFIX}{version}-{}", std::process::id()));
        let res = (|| {
            let (q, a, _) = package::extract(pkg, &tmp, None, trust)?;
            if q.sums != p.sums {
                return Err("package changed during install".to_string());
            }
            let sums = tmp.join(SUMS_FILE);
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&sums)
                .map_err(|e| err(&sums, e))?;
            f.write_all(p.sums.as_bytes())
                .and_then(|()| f.sync_all())
                .map_err(|e| err(&sums, e))?;
            // Windows does not rename a folder with an open file inside.
            drop(f);
            crash_point("extracted");
            sync_tree(&tmp)?;
            crash_point("synced");
            crate::osutil::rename(&tmp, &vdir).map_err(|e| err(&vdir, e))?;
            sync_dir(&dir)?;
            crash_point("renamed");
            Ok(a)
        })();
        match res {
            Ok(a) => arch = Some(a),
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp);
                return Err(e);
            }
        }
    }

    let old = read_link(&dir, CURRENT);
    if old.as_deref() != Some(version.as_str()) {
        if let Some(old) = &old {
            swap_link(&dir, PREVIOUS, old)?;
            crash_point("previous");
        }
        swap_link(&dir, CURRENT, &version)?;
        crash_point("linked");
    }
    prune(&dir)?;
    let previous = old.filter(|o| *o != version);
    Ok(Installed {
        name,
        version,
        arch,
        signer,
        previous,
    })
}

/// Refuses a manifest the daemon would not run (faz-8/06e P3): invalid on
/// its own, or claiming a name, topic or device another installed slot
/// already holds. The daemon checks again at start and skips what fails.
fn check_against_installed(root: &Path, m: &crate::manifest::Manifest) -> Result<(), String> {
    use crate::manifest::{self, Loaded};
    let file = root
        .join(&m.name)
        .join(CURRENT)
        .join(manifest::MANIFEST_FILE);
    let errs = manifest::validate(&file, m);
    let own = root.join(&m.name);
    let own = fs::canonicalize(&own).unwrap_or(own);
    let mut set: Vec<Loaded> = match manifest::discover(root) {
        Ok(files) => files
            .into_iter()
            .filter(|f| !f.starts_with(&own))
            .filter_map(|f| manifest::load(&f).ok())
            .collect(),
        Err(_) => Vec::new(), // no slots folder yet
    };
    // Last: a conflict is reported on the later claimant, the new one.
    set.push(Loaded {
        file: file.clone(),
        manifest: m.clone(),
    });
    let (set_errs, _) = manifest::validate_set(&set);
    let mine: Vec<String> = errs
        .iter()
        .chain(set_errs.iter().filter(|e| e.file == file))
        .map(|e| e.to_string())
        .collect();
    if mine.is_empty() {
        Ok(())
    } else {
        Err(format!("{} {}: {}", m.name, m.version, mine.join("; ")))
    }
}

/// Lock file of a slot folder: installs, rollbacks, recovery and removal
/// of one slot run one at a time, whichever process does them.
const LOCK: &str = ".serveslot-lock";
/// How long a slot change waits for another to finish.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(30);

fn lock_slot(dir: &Path) -> Result<File, String> {
    crate::osutil::lock(&dir.join(LOCK), LOCK_WAIT).map_err(|e| err(dir, e))
}

/// Cleans up one slot folder after a crash; see the module docs.
fn recover_slot(dir: &Path) -> Result<(), String> {
    let mut changed = false;
    for e in fs::read_dir(dir).map_err(|e| err(dir, e))? {
        let e = e.map_err(|e| err(dir, e))?;
        let n = e.file_name();
        let n = n.to_string_lossy();
        if n.starts_with(TMP_PREFIX) {
            fs::remove_dir_all(e.path()).map_err(|x| err(&e.path(), x))?;
            changed = true;
        } else if n.ends_with(NEW_SUFFIX) {
            fs::remove_file(e.path()).map_err(|x| err(&e.path(), x))?;
            changed = true;
        }
    }
    if changed {
        sync_dir(dir)?;
    }
    prune(dir)
}

/// Removes version folders that neither `current` nor `previous` names.
/// Without `current` nothing was ever committed: every version goes.
fn prune(dir: &Path) -> Result<(), String> {
    let current = read_link(dir, CURRENT);
    let mut previous = read_link(dir, PREVIOUS);
    if current.is_none() && previous.is_some() {
        fs::remove_file(dir.join(PREVIOUS)).map_err(|e| err(dir, e))?;
        previous = None;
    }
    let keep = [current, previous];
    let mut changed = false;
    for e in fs::read_dir(dir).map_err(|e| err(dir, e))? {
        let e = e.map_err(|e| err(dir, e))?;
        let n = e.file_name().to_string_lossy().into_owned();
        let is_dir = e.file_type().map_err(|x| err(dir, x))?.is_dir();
        if is_dir && !n.starts_with('.') && !keep.iter().any(|k| k.as_deref() == Some(&n)) {
            match fs::remove_dir_all(e.path()) {
                Ok(()) => changed = true,
                // Windows: a running executable cannot be deleted (the
                // runtime rolling back from its own version); the folder
                // goes at the next prune.
                Err(x) if cfg!(windows) && x.kind() == std::io::ErrorKind::PermissionDenied => {}
                Err(x) => return Err(err(&e.path(), x)),
            }
        }
    }
    if changed {
        sync_dir(dir)?;
    }
    Ok(())
}

/// Recovers every installed slot under `root` (folders with the marker;
/// anything else is left alone). Run at start-up and before installing.
pub fn recover(root: &Path) -> Result<(), String> {
    let Ok(entries) = fs::read_dir(root) else {
        return Ok(());
    };
    for e in entries {
        let p = e.map_err(|e| err(root, e))?.path();
        if p.join(MARKER).is_file() {
            let _lock = lock_slot(&p)?;
            recover_slot(&p)?;
        }
    }
    Ok(())
}

/// File that marks a slot as uninstalled: the runtime stops its plugin,
/// cleans up its sandbox and deletes the folder (a running executable
/// keeps its folder from being deleted on Windows).
pub const REMOVED: &str = "removed";

/// `serveslotd uninstall`: marks slot `name` under `root` as removed.
/// Returns the slot folder.
pub fn mark_removed(root: &Path, name: &str) -> Result<PathBuf, String> {
    let slot = root.join(name);
    if !slot.join(MARKER).is_file() {
        return Err(format!("{}: not an installed slot", slot.display()));
    }
    let _lock = lock_slot(&slot)?;
    File::create(slot.join(REMOVED))
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("{}: {e}", slot.display()))?;
    Ok(slot)
}

/// Deletes a slot marked removed, the mark last: a folder that cannot be
/// deleted yet (a file still in use) stays marked and is tried again.
pub fn delete_removed(slot: &Path) -> std::io::Result<()> {
    let lock = crate::osutil::lock(&slot.join(LOCK), LOCK_WAIT)?;
    for e in fs::read_dir(slot)? {
        let e = e?;
        if e.file_name() == REMOVED || e.file_name() == LOCK {
            continue;
        }
        if e.file_type()?.is_dir() {
            fs::remove_dir_all(e.path())?;
        } else {
            fs::remove_file(e.path())?;
        }
    }
    // Windows cannot remove a folder with an open file in it.
    drop(lock);
    fs::remove_dir_all(slot)
}

/// True for a slot `serveslotd uninstall` marked.
pub fn is_removed(slot: &Path) -> bool {
    slot.join(REMOVED).is_file()
}

/// The version folder `current` names, for a managed slot folder (none
/// for a slot marked removed).
pub fn current_dir(slot: &Path) -> Option<PathBuf> {
    slot.join(MARKER).is_file().then_some(())?;
    if is_removed(slot) {
        return None;
    }
    read_link(slot, CURRENT).map(|v| slot.join(v))
}

/// Points `current` (and `previous`) of a slot at `version`, which must be
/// on disk, and removes other versions: used when a new version failed.
pub fn rollback(slot: &Path, version: &str) -> Result<(), String> {
    check_component("version", version)?;
    if !slot.join(version).is_dir() {
        return Err(format!(
            "{}: version {version} is not on disk",
            slot.display()
        ));
    }
    let _lock = lock_slot(slot)?;
    swap_link(slot, PREVIOUS, version)?;
    swap_link(slot, CURRENT, version)?;
    prune(slot)
}

/// Status file of a slot: the last update event, as one JSON object.
pub const STATUS_FILE: &str = "update.json";

fn json_str(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o += "\\\"",
            '\\' => o += "\\\\",
            c if (c as u32) < 0x20 => o += &format!("\\u{:04x}", c as u32),
            c => o.push(c),
        }
    }
    o + "\""
}

/// Writes the slot's status file atomically: `event` is "ok",
/// "rolled_back" or "not_applied"; `tried` the new version, `running`
/// the one in use.
pub fn write_status(
    slot: &Path,
    event: &str,
    tried: &str,
    running: &str,
    reason: &str,
) -> Result<(), String> {
    let at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let text = format!(
        "{{\"event\": {}, \"tried\": {}, \"running\": {}, \"reason\": {}, \"unix_time\": {at}}}\n",
        json_str(event),
        json_str(tried),
        json_str(running),
        json_str(reason)
    );
    let tmp = slot.join(format!("{STATUS_FILE}{NEW_SUFFIX}"));
    crate::osutil::write_synced(&tmp, text.as_bytes()).map_err(|e| err(&tmp, e))?;
    crate::osutil::rename(&tmp, &slot.join(STATUS_FILE)).map_err(|e| err(&tmp, e))?;
    sync_dir(slot)
}

#[cfg(test)]
mod tests {
    use super::{check_component, version_cmp};

    /// faz-8/06e P7: a slot change waits for one in progress elsewhere
    /// (another process holds the lock: here another open file).
    #[test]
    fn slot_changes_wait_for_the_lock() {
        use std::time::{Duration, Instant};
        let slot = std::env::temp_dir().join(format!("serveslot-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&slot);
        std::fs::create_dir_all(slot.join("1.0.0")).unwrap();
        std::fs::write(slot.join(super::MARKER), b"").unwrap();
        let held = super::lock_slot(&slot).unwrap();
        let t0 = Instant::now();
        let s2 = slot.clone();
        let other = std::thread::spawn(move || super::rollback(&s2, "1.0.0"));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!other.is_finished(), "rollback ran under a held lock");
        drop(held);
        other.join().unwrap().unwrap();
        assert!(t0.elapsed() >= Duration::from_millis(300));
        assert_eq!(
            super::read_link(&slot, super::CURRENT).as_deref(),
            Some("1.0.0")
        );
        let _ = std::fs::remove_dir_all(&slot);
    }

    #[test]
    fn versions_cannot_take_slot_file_names() {
        for bad in [
            "removed",
            "trial",
            "update.json",
            "current",
            "x.new",
            ".hidden",
            "1 0",
            "a/b",
            "C:1",
        ] {
            assert!(check_component("version", bad).is_err(), "{bad:?}");
        }
        for good in ["1.2.0", "1.0.0-rc.1", "2+build7", "v3_beta"] {
            check_component("version", good).unwrap();
        }
    }
    use std::cmp::Ordering::*;

    #[test]
    fn versions_order() {
        for (a, b, o) in [
            ("1.0.0", "1.0.0", Equal),
            ("1.0.10", "1.0.9", Greater),
            ("2", "10", Less),
            ("1.0", "1.0.1", Less),
            ("1.0.0-rc1", "1.0.0", Less),
            ("1.0.0-rc.2", "1.0.0-rc.10", Less),
            ("1.0.0+build7", "1.0.0", Equal),
            ("1.0.0", "0.9.99", Greater),
            ("1.a", "1.b", Less),
        ] {
            assert_eq!(version_cmp(a, b), o, "{a} vs {b}");
            assert_eq!(version_cmp(b, a), o.reverse(), "{b} vs {a}");
        }
    }
}
