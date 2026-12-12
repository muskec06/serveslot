//! Small file-system and process helpers that differ between Unix and
//! Windows (faz-3/02c): file modes, random bytes, directory sync, slot
//! links and the crash test hook.

use std::fs;
use std::io;
use std::path::Path;

/// Opens a new file for writing, failing if anything exists at `path`
/// (never follows or overwrites). `mode` is the Unix permission; Windows
/// files inherit the folder's ACL.
pub fn create_new(path: &Path, mode: u32) -> io::Result<fs::File> {
    let mut o = fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, mode);
    #[cfg(windows)]
    let _ = mode;
    o.open(path)
}

/// Takes an exclusive lock on `path` (created if missing), waiting up to
/// `wait`; released when the returned file is dropped. Unix: `flock`;
/// Windows: the file opened without sharing read or write (deleting stays
/// allowed, so a locked folder can still be removed).
pub fn lock(path: &Path, wait: std::time::Duration) -> io::Result<fs::File> {
    let end = std::time::Instant::now() + wait;
    loop {
        match try_lock(path) {
            Ok(Some(f)) => return Ok(f),
            Ok(None) if std::time::Instant::now() < end => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Ok(None) => {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    format!("{} is locked by another serveslotd", path.display()),
                ))
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(unix)]
fn try_lock(path: &Path) -> io::Result<Option<fs::File>> {
    use rustix::fs::{flock, FlockOperation};
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    match flock(&f, FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(Some(f)),
        Err(rustix::io::Errno::WOULDBLOCK) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[cfg(windows)]
fn try_lock(path: &Path) -> io::Result<Option<fs::File>> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_DELETE: u32 = 4;
    const ERROR_SHARING_VIOLATION: i32 = 32;
    match fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(FILE_SHARE_DELETE)
        .open(path)
    {
        Ok(f) => Ok(Some(f)),
        Err(e) if e.raw_os_error() == Some(ERROR_SHARING_VIOLATION) => Ok(None),
        Err(e) => Err(e),
    }
}

/// A new, unpredictable temporary file next to `path`, opened with
/// [`create_new`] (faz-8/06e P8: a fixed `<path>.tmp` name lets anyone who
/// can write the folder plant a symlink that the writer then follows).
pub fn create_temp_beside(path: &Path, mode: u32) -> io::Result<(std::path::PathBuf, fs::File)> {
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut r = [0u8; 8];
    random(&mut r)?;
    let suffix: String = r.iter().map(|b| format!("{b:02x}")).collect();
    let tmp = dir.join(format!(".{name}.{suffix}.tmp"));
    let f = create_new(&tmp, mode)?;
    Ok((tmp, f))
}

/// Replaces `path` with `bytes` atomically: a [`create_temp_beside`] file,
/// synced, then renamed over `path` (a symlink at `path` is replaced, not
/// followed).
pub fn write_replace(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    use std::io::Write;
    let (tmp, mut f) = create_temp_beside(path, mode)?;
    let res = f
        .write_all(bytes)
        .and_then(|()| f.sync_all())
        .and_then(|()| {
            drop(f);
            rename(&tmp, path)
        });
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

/// Sets the Unix permission of an open file (umask-proof); nothing on
/// Windows.
pub fn set_mode(f: &fs::File, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(fs::Permissions::from_mode(mode))
    }
    #[cfg(windows)]
    {
        let _ = (f, mode);
        Ok(())
    }
}

/// Fills `buf` from the system's secure random source.
pub fn random(buf: &mut [u8]) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Read;
        fs::File::open("/dev/urandom")?.read_exact(buf)
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::Security::Cryptography::{
            BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        };
        #[allow(unsafe_code)]
        // SAFETY: FFI boundary; `buf` is valid for `buf.len()` bytes and the
        // system RNG needs no algorithm handle.
        let st = unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                buf.as_mut_ptr(),
                buf.len() as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if st != 0 {
            return Err(io::Error::other(format!("BCryptGenRandom: {st:#x}")));
        }
        Ok(())
    }
}

/// Makes a folder's entries durable (fsync of the folder). Windows has no
/// folder flush; NTFS journals its metadata.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        fs::File::open(dir)?.sync_all()
    }
    #[cfg(windows)]
    {
        let _ = dir;
        Ok(())
    }
}

/// Writes `bytes` to a new or truncated file at `path` and syncs it (on
/// Windows a file must be open for writing to be flushed).
pub fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut f = fs::File::create(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// `fs::rename`. On Windows a rename that is denied (the target is open in
/// a reader that does not share deletion, or a virus scanner still has a
/// freshly written file open) is retried for up to 5 s.
pub fn rename(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            match fs::rename(from, to) {
                Err(e)
                    if e.kind() == io::ErrorKind::PermissionDenied
                        && std::time::Instant::now() < end =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                r => return r,
            }
        }
    }
    #[cfg(unix)]
    fs::rename(from, to)
}

/// Writes a slot pointer (`current`, `previous`) at `link` naming `target`,
/// a folder next to it. Unix: a symbolic link. Windows: a small file
/// holding the name (symbolic links need a privilege there; D-041).
/// Callers write it under a temporary name and rename it over the old one.
pub fn write_pointer(target: &str, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        use std::io::Write;
        let mut f = std::fs::File::create(link)?;
        f.write_all(target.as_bytes())?;
        f.sync_all()
    }
}

/// The folder name a slot pointer written by [`write_pointer`] names. On
/// Windows a symbolic link (made by hand) is read as well.
pub fn read_pointer(link: &Path) -> Option<String> {
    #[cfg(windows)]
    {
        let meta = std::fs::symlink_metadata(link).ok()?;
        if meta.is_file() {
            let t = std::fs::read_to_string(link).ok()?;
            let t = t.trim();
            return (!t.is_empty()).then(|| t.to_string());
        }
    }
    std::fs::read_link(link)
        .ok()
        .and_then(|t| t.to_str().map(str::to_string))
}

/// Test hook: ends this process at once, as a crash would (SIGKILL on
/// Unix, immediate termination on Windows).
pub fn crash_now() -> ! {
    #[cfg(unix)]
    {
        let _ =
            rustix::process::kill_process(rustix::process::getpid(), rustix::process::Signal::KILL);
    }
    std::process::abort()
}

#[cfg(all(test, unix))]
mod tests {
    /// faz-8/06e P8: neither a symlink at the old fixed temporary name nor
    /// one at the target itself is followed.
    #[test]
    fn replacing_a_file_follows_no_symlink() {
        let d = std::env::temp_dir().join(format!("serveslot-p8-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let victim = d.join("victim");
        std::fs::write(&victim, "keep").unwrap();
        let out = d.join("metrics.prom");
        std::os::unix::fs::symlink(&victim, d.join("metrics.prom.tmp")).unwrap();
        super::write_replace(&out, b"one", 0o644).unwrap();
        std::os::unix::fs::symlink(&victim, d.join("key.pub")).unwrap();
        super::write_replace(&d.join("key.pub"), b"two", 0o644).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "one");
        let md = std::fs::symlink_metadata(d.join("key.pub")).unwrap();
        assert!(md.file_type().is_file());
        // No temporary file is left behind.
        let left: Vec<_> = std::fs::read_dir(&d)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name().to_string_lossy().ends_with(".tmp")
                    && e.path() != d.join("metrics.prom.tmp")
            })
            .collect();
        assert!(left.is_empty(), "{left:?}");
        let _ = std::fs::remove_dir_all(&d);
    }
}
