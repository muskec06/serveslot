//! Windows sandbox (faz-3/04, D-037): every plugin runs in an AppContainer
//! of its own. An AppContainer process can open only objects whose ACL
//! names its SID (or "ALL APPLICATION PACKAGES", as the system folders do),
//! so the runtime adds an allow entry for the plugin's SID to each path the
//! plugin may use: read and execute on its package folder, its executable
//! and `needs.read`; full access on its work folder and `needs.write`.
//! Network access is the `internetClient` capability, given only with
//! `needs.net`. Handles the runtime hands over (control channel, log pipe,
//! shared memory, events) need no ACL: they are already open.
//!
//! The ACL entries stay on the paths while the plugin is installed (they
//! merge with an existing entry of the same SID, so restarts do not grow
//! the ACL); granting a large folder tree takes as long as Windows needs to
//! propagate the entry. When a plugin is removed, [`forget`] takes its
//! entries off the paths and deletes its AppContainer profile (faz-3/07d). When no
//! AppContainer can be created, [`Support::missing`] says so and `strict`
//! plugins do not start.

#![allow(unsafe_code)]

use std::ffi::{c_void, OsStr};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{
    LocalFree, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSidToSidW, GetNamedSecurityInfoW, SetEntriesInAclW,
    SetNamedSecurityInfoW, ACCESS_MODE, EXPLICIT_ACCESS_W, GRANT_ACCESS, NO_MULTIPLE_TRUSTEE,
    REVOKE_ACCESS, SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_WELL_KNOWN_GROUP, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    CopySid, FreeSid, GetLengthSid, ACL, DACL_SECURITY_INFORMATION, NO_INHERITANCE, PSID,
    SID_AND_ATTRIBUTES, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ,
};

/// `SE_GROUP_ENABLED`: a capability the token actually carries.
const SE_GROUP_ENABLED: u32 = 4;
/// The `internetClient` capability (outgoing connections to the internet).
const INTERNET_CLIENT: &str = "S-1-15-3-1";

/// What the system offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Support {
    /// AppContainer profiles can be created and used.
    pub appcontainer: bool,
}

impl Support {
    /// The first missing feature, if any (a `strict` plugin will not start).
    pub fn missing(self) -> Option<&'static str> {
        (!self.appcontainer).then_some("AppContainer")
    }

    pub fn files(self) -> bool {
        self.appcontainer
    }

    pub fn net(self) -> bool {
        self.appcontainer
    }

    /// AppContainer limits objects, not individual system calls.
    pub fn syscalls(self) -> bool {
        false
    }

    pub fn warnings(self) -> Vec<String> {
        if self.appcontainer {
            Vec::new()
        } else {
            vec!["AppContainer unavailable: plugins can read and write any file their user can (strict plugins will not start)".into()]
        }
    }

    pub fn json_fields(self) -> String {
        format!("\"appcontainer\": {}", self.appcontainer)
    }
}

/// One plugin's file and network allowances.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// `<plugin>:<work folder>`: names the AppContainer profile.
    pub name: String,
    /// Unused on Windows (folders the plugin may list are part of `read`).
    pub list: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    pub net: bool,
}

/// System locations every program may read: on Windows they already allow
/// "ALL APPLICATION PACKAGES", nothing to add.
pub const SYSTEM_READ: [&str; 0] = [];

/// Device paths a plugin may read and write (`NUL` needs no entry).
pub const DEV_RW: [&str; 0] = [];

/// A security identifier owned by this process.
#[derive(Debug, Clone)]
pub struct Sid(Vec<u8>);

impl Sid {
    /// Copies a system-allocated SID.
    fn copy(p: PSID) -> io::Result<Self> {
        // SAFETY: FFI boundary; `p` is a valid SID from the system.
        let len = unsafe { GetLengthSid(p) };
        let mut buf = vec![0u8; len as usize];
        // SAFETY: `buf` has room for `len` bytes.
        if unsafe { CopySid(len, buf.as_mut_ptr().cast(), p) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(buf))
    }

    fn from_string(s: &str) -> io::Result<Self> {
        let w = wide(OsStr::new(s));
        let mut p: PSID = std::ptr::null_mut();
        // SAFETY: FFI boundary; NUL-terminated string, valid out-pointer.
        if unsafe { ConvertStringSidToSidW(w.as_ptr(), &mut p) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let sid = Self::copy(p);
        // SAFETY: allocated by ConvertStringSidToSidW with LocalAlloc.
        unsafe { LocalFree(p) };
        sid
    }

    /// Pointer for APIs that take a `PSID` (they do not write through it).
    pub fn as_psid(&self) -> PSID {
        self.0.as_ptr() as PSID
    }
}

/// An AppContainer to start a plugin in: its SID and capabilities.
#[derive(Debug, Clone)]
pub struct Container {
    pub sid: Sid,
    pub capabilities: Vec<Sid>,
}

impl Container {
    /// The capabilities as `SID_AND_ATTRIBUTES` (pointing into `self`).
    pub fn capability_list(&self) -> Vec<SID_AND_ATTRIBUTES> {
        self.capabilities
            .iter()
            .map(|s| SID_AND_ATTRIBUTES {
                Sid: s.as_psid(),
                Attributes: SE_GROUP_ENABLED,
            })
            .collect()
    }
}

/// The container a plugin starts in, or nothing when the sandbox is off.
#[derive(Debug, Default)]
pub struct Prepared {
    pub container: Option<Container>,
}

impl Prepared {
    pub fn build(support: Support, rules: &Rules) -> io::Result<Self> {
        if !support.appcontainer {
            return Ok(Self::default());
        }
        let sid = profile(&profile_name(&rules.name))?;
        for p in &rules.read {
            grant_if_allowed(p, &sid, FILE_GENERIC_READ | FILE_GENERIC_EXECUTE)?;
        }
        for p in &rules.write {
            grant_if_allowed(p, &sid, FILE_ALL_ACCESS)?;
        }
        let mut capabilities = Vec::new();
        if rules.net {
            capabilities.push(Sid::from_string(INTERNET_CLIENT)?);
        }
        Ok(Self {
            container: Some(Container { sid, capabilities }),
        })
    }
}

/// Can this system create an AppContainer profile?
/// Checked once per process: creating the same profile from several
/// threads at once can fail (seen in CI with parallel tests).
pub fn probe() -> Support {
    static SUPPORT: std::sync::OnceLock<Support> = std::sync::OnceLock::new();
    *SUPPORT.get_or_init(|| match profile("serveslot.probe") {
        Ok(_) => Support { appcontainer: true },
        Err(e) => {
            eprintln!("serveslot: AppContainer unavailable: {e}");
            Support::default()
        }
    })
}

/// `serveslot.<plugin>.<hash of name and work folder>`: at most 64
/// characters, letters, digits, `.` and `-` as profile names allow.
pub fn profile_name(name: &str) -> String {
    let (plugin, _) = name.split_once(':').unwrap_or((name, ""));
    let clean: String = plugin
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .take(36)
        .collect();
    let hash = crate::sha256::hex(&crate::sha256::digest(name.as_bytes()));
    format!("serveslot.{clean}.{}", &hash[..16])
}

/// The SID of AppContainer profile `name`, creating the profile if needed.
fn profile(name: &str) -> io::Result<Sid> {
    // One profile operation at a time in this process (see `probe`).
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ensure_packages_dir();
    let w = wide(OsStr::new(name));
    let mut p: PSID = std::ptr::null_mut();
    // SAFETY: FFI boundary; NUL-terminated strings (display name and
    // description = the name), no capabilities, valid out-pointer.
    let hr = unsafe {
        CreateAppContainerProfile(
            w.as_ptr(),
            w.as_ptr(),
            w.as_ptr(),
            std::ptr::null(),
            0,
            &mut p,
        )
    };
    let exists = hresult_from_win32(ERROR_ALREADY_EXISTS);
    // The first profile on a fresh account failed with
    // ERROR_PATH_NOT_FOUND in CI although the profile was registered (later
    // processes found it): `ensure_packages_dir` prevents it, and the SID
    // is derived from the name in that case too.
    if hr == exists || hr == hresult_from_win32(ERROR_PATH_NOT_FOUND) {
        // SAFETY: as above.
        let hr = unsafe { DeriveAppContainerSidFromAppContainerName(w.as_ptr(), &mut p) };
        if hr < 0 {
            return Err(io::Error::other(format!(
                "DeriveAppContainerSidFromAppContainerName({name}): {hr:#x}"
            )));
        }
    } else if hr < 0 {
        return Err(io::Error::other(format!(
            "CreateAppContainerProfile({name}): {hr:#x}"
        )));
    }
    let sid = Sid::copy(p);
    // SAFETY: both functions allocate the SID for FreeSid.
    unsafe { FreeSid(p) };
    sid
}

/// The SID profile `name` has (or would have); creates nothing.
fn derive(name: &str) -> io::Result<Sid> {
    let w = wide(OsStr::new(name));
    let mut p: PSID = std::ptr::null_mut();
    // SAFETY: FFI boundary; NUL-terminated name, valid out-pointer.
    let hr = unsafe { DeriveAppContainerSidFromAppContainerName(w.as_ptr(), &mut p) };
    if hr < 0 {
        return Err(io::Error::other(format!(
            "DeriveAppContainerSidFromAppContainerName({name}): {hr:#x}"
        )));
    }
    let sid = Sid::copy(p);
    // SAFETY: allocated for FreeSid.
    unsafe { FreeSid(p) };
    sid
}

/// The AppContainer SID of a plugin's rules name, as `S-1-15-2-...`.
pub fn container_sid(rules_name: &str) -> io::Result<String> {
    let sid = derive(&profile_name(rules_name))?;
    let mut s: *mut u16 = std::ptr::null_mut();
    // SAFETY: FFI boundary; a valid SID, out-pointer freed with LocalFree.
    if unsafe { ConvertSidToStringSidW(sid.as_psid(), &mut s) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a NUL-terminated string from ConvertSidToStringSidW.
    let len = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
    // SAFETY: `len` u16s are valid, then the allocation is freed.
    let out = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, len) });
    // SAFETY: `s` came from ConvertSidToStringSidW and is freed once.
    unsafe { LocalFree(s.cast()) };
    Ok(out)
}

/// A removed plugin: takes its SID's entries off every path of `rules`
/// and deletes its AppContainer profile. Paths that are gone or whose ACL
/// we may not change are skipped.
pub fn forget(rules: &Rules) -> io::Result<()> {
    let name = profile_name(&rules.name);
    let sid = derive(&name)?;
    for p in rules.read.iter().chain(&rules.write) {
        match set_entry(p, &sid, 0, REVOKE_ACCESS) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => {}
            r => r?,
        }
    }
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let w = wide(OsStr::new(&name));
    // SAFETY: FFI boundary; NUL-terminated profile name.
    let hr = unsafe { DeleteAppContainerProfile(w.as_ptr()) };
    if hr < 0 && hr != hresult_from_win32(ERROR_FILE_NOT_FOUND) {
        return Err(io::Error::other(format!(
            "DeleteAppContainerProfile({name}): {hr:#x}"
        )));
    }
    Ok(())
}

/// AppContainer folders live in `%LOCALAPPDATA%\Packages`, which a fresh
/// account (a CI runner, a service account) may not have yet.
fn ensure_packages_dir() {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let _ = std::fs::create_dir_all(Path::new(&local).join("Packages"));
    }
}

fn hresult_from_win32(e: u32) -> i32 {
    ((e & 0xFFFF) | 0x8007_0000) as i32
}

/// [`grant`], skipping paths whose ACL we may not change (system files
/// such as `cmd.exe` belong to TrustedInstaller; they already allow
/// "ALL APPLICATION PACKAGES" to read and execute). A plugin that still
/// lacks access fails on that path, visibly in its log.
fn grant_if_allowed(path: &Path, sid: &Sid, access: u32) -> io::Result<()> {
    match grant(path, sid, access) {
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied => Ok(()),
        r => r,
    }
}

/// Adds an allow entry for `sid` with `access` to `path` (inherited by
/// everything below a folder). A path that does not exist is skipped: the
/// plugin cannot reach it either way.
fn grant(path: &Path, sid: &Sid, access: u32) -> io::Result<()> {
    set_entry(path, sid, access, GRANT_ACCESS)
}

/// Grants `access` to `sid` on `path`, or (`REVOKE_ACCESS`) removes every
/// entry of `sid` there.
fn set_entry(path: &Path, sid: &Sid, access: u32, mode: ACCESS_MODE) -> io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let w = wide(path.as_os_str());
    let mut old: *mut ACL = std::ptr::null_mut();
    let mut sd: *mut c_void = std::ptr::null_mut();
    // SAFETY: FFI boundary; NUL-terminated path, valid out-pointers; only
    // the DACL is asked for.
    let e = unsafe {
        GetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut old,
            std::ptr::null_mut(),
            &mut sd,
        )
    };
    if e != ERROR_SUCCESS {
        return Err(acl_error("GetNamedSecurityInfoW", path, e));
    }
    let entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: access,
        grfAccessMode: mode,
        grfInheritance: if path.is_dir() {
            SUB_CONTAINERS_AND_OBJECTS_INHERIT
        } else {
            NO_INHERITANCE
        },
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_WELL_KNOWN_GROUP,
            ptstrName: sid.as_psid().cast(),
        },
    };
    let mut new: *mut ACL = std::ptr::null_mut();
    // SAFETY: one valid entry; `old` belongs to `sd`, still alive.
    let e = unsafe { SetEntriesInAclW(1, &entry, old, &mut new) };
    let result = if e != ERROR_SUCCESS {
        Err(acl_error("SetEntriesInAclW", path, e))
    } else {
        // SAFETY: FFI boundary; `new` is a valid ACL from SetEntriesInAclW.
        let e = unsafe {
            SetNamedSecurityInfoW(
                w.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                new,
                std::ptr::null(),
            )
        };
        // SAFETY: allocated by SetEntriesInAclW with LocalAlloc.
        unsafe { LocalFree(new.cast()) };
        if e != ERROR_SUCCESS {
            Err(acl_error("SetNamedSecurityInfoW", path, e))
        } else {
            Ok(())
        }
    };
    // SAFETY: allocated by GetNamedSecurityInfoW with LocalAlloc.
    unsafe { LocalFree(sd) };
    result
}

fn acl_error(call: &str, path: &Path, code: u32) -> io::Error {
    io::Error::new(
        io::Error::from_raw_os_error(code as i32).kind(),
        format!("{call}({}): os error {code}", path.display()),
    )
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_names_are_short_safe_and_distinct() {
        let a = profile_name(r"cam era:C:\state\a\work");
        let b = profile_name(r"cam era:C:\state\b\work");
        assert!(a.starts_with("serveslot.cam-era."), "{a}");
        assert_ne!(a, b);
        let long = profile_name(&format!("{}:x", "p".repeat(200)));
        assert!(long.len() <= 64, "{long}");
    }

    #[test]
    fn hresult_of_already_exists() {
        assert_eq!(hresult_from_win32(ERROR_ALREADY_EXISTS) as u32, 0x8007_00B7);
    }
}
