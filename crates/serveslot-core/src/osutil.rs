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

/// A symbolic link `link` -> `target` (a folder name next to it). On
/// Windows this needs the symlink privilege (administrators, services, or
/// developer mode); slots on Windows are revisited with the service step.
pub fn symlink(target: &str, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, link)
    }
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
