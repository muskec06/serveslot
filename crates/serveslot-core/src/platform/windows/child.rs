//! Windows plugin processes (faz-3/02c): each plugin starts suspended with
//! `CreateProcessW`, inheriting only an explicit handle list (its log pipe,
//! its control channel end and NUL as stdin), is put into its own Job
//! object and then resumed. The Job object is the plugin's group: ending
//! it ends every process the plugin started, and since it is created with
//! `KILL_ON_JOB_CLOSE`, a runtime that dies takes its plugins with it (the
//! role of `PR_SET_PDEATHSIG` on Linux).

#![allow(unsafe_code)]

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serveslot_proto::os::{BorrowedFd, OwnedFd};
use windows_sys::Win32::Foundation::{
    SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectBasicAccountingInformation,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, ResumeThread, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

use windows_sys::Win32::Security::{SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES};

use super::sandbox::Container;
use crate::supervisor::Exit;

/// Exit code of processes the runtime ends (there is no signal number).
const KILLED: u32 = 1;

/// Nothing to protect: Windows has no OOM killer that picks the runtime.
pub fn protect_from_oom_killer() {}

/// Job objects already keep a plugin's descendants together.
pub fn become_subreaper() -> io::Result<()> {
    Ok(())
}

/// An anonymous pipe; neither end is inheritable.
pub fn cloexec_pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let (mut rd, mut wr): (HANDLE, HANDLE) = (std::ptr::null_mut(), std::ptr::null_mut());
    // SAFETY: FFI boundary; both out-pointers are valid, no security
    // attributes means the handles are not inheritable.
    if unsafe { CreatePipe(&mut rd, &mut wr, std::ptr::null(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both handles were just created and are owned by nobody else.
    Ok(unsafe {
        (
            OwnedHandle::from_raw_handle(rd),
            OwnedHandle::from_raw_handle(wr),
        )
    })
}

/// Handles are created non-inheritable; only the spawn's explicit list is
/// passed on.
pub fn mark_inherited_cloexec() {}

pub fn probe_mount_namespace() -> bool {
    false
}

pub fn probe_net_namespace() -> bool {
    false
}

/// Nothing to record: `KILL_ON_JOB_CLOSE` ends a dead runtime's plugins.
pub fn record_plugin(_dir: &Path, _g: &Group) {}

pub fn forget_plugin(_dir: &Path) {}

pub fn stop_leftover(_dir: &Path) -> Option<u32> {
    None
}

/// A running plugin: its main process and its Job object.
#[derive(Debug, Clone)]
pub struct Group {
    pid: u32,
    process: Arc<OwnedHandle>,
    job: Arc<OwnedHandle>,
}

impl Group {
    pub fn pid(&self) -> u32 {
        self.pid
    }

    /// The main process (for handing handles to the plugin).
    pub fn process(&self) -> BorrowedFd<'_> {
        use std::os::windows::io::AsHandle;
        self.process.as_handle()
    }

    /// Windows has no polite stop for a console-less process: this ends
    /// the Job at once, like [`kill`](Self::kill).
    pub fn terminate(&self) {
        self.kill();
    }

    /// Ends every process in the Job.
    pub fn kill(&self) {
        // SAFETY: FFI boundary; the job handle is valid while `self` lives.
        unsafe { TerminateJobObject(self.job.as_raw_handle(), KILLED) };
    }

    /// Like the Unix version: `None` when no process of the Job is left,
    /// otherwise `Some(exit of the main process)` (inner `None` while it
    /// runs, or when `main` is false).
    pub fn reap(&self, main: bool) -> Option<Option<Exit>> {
        if main {
            let h = self.process.as_raw_handle();
            // SAFETY: FFI boundary; the process handle is valid.
            if unsafe { WaitForSingleObject(h, 0) } == WAIT_OBJECT_0 {
                let mut code = 0u32;
                // SAFETY: as above; `code` is a valid out-pointer.
                unsafe { GetExitCodeProcess(h, &mut code) };
                return Some(Some(Exit::Code(code as i32)));
            }
            return Some(None);
        }
        (self.active() > 0).then_some(None)
    }

    /// Waits a little while processes of the Job are left; false when none
    /// are.
    pub fn reap_blocking(&self) -> bool {
        if self.active() == 0 {
            return false;
        }
        std::thread::sleep(Duration::from_millis(10));
        true
    }

    fn active(&self) -> u32 {
        // SAFETY: an all-zero accounting struct is a valid value.
        let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: FFI boundary; `info` is a valid buffer of the given size.
        let ok = unsafe {
            QueryInformationJobObject(
                self.job.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            0
        } else {
            info.ActiveProcesses
        }
    }
}

/// What [`spawn`] starts.
pub struct Spawn<'a> {
    pub exec: &'a Path,
    pub args: &'a [String],
    /// Variables besides the base set (see [`environment`]).
    pub vars: Vec<(String, OsString)>,
    pub work: &'a Path,
    /// stdout and stderr.
    pub stdout: OwnedFd,
    /// The plugin's control channel end (its value is in `vars`).
    pub control: OwnedFd,
    /// The AppContainer to start in (`None`: the runtime user's rights).
    pub container: Option<&'a Container>,
    /// Memory and CPU limits for the plugin's Job object.
    pub limits: &'a super::limits::Prepared,
}

/// Starts a plugin in a new Job object.
pub fn spawn(s: Spawn<'_>) -> io::Result<Group> {
    let nul = std::fs::OpenOptions::new().read(true).open("NUL")?;
    let nul = OwnedHandle::from(nul);
    let inherit = [
        nul.as_raw_handle(),
        s.stdout.as_raw_handle(),
        s.control.as_raw_handle(),
    ];
    // The handle list only works on inheritable handles. They become
    // inheritable here and are closed in this process right after the
    // spawn; a `CreateProcess` elsewhere in the runtime with
    // `bInheritHandles` and no list could pick them up in between (the
    // runtime starts no other processes while running plugins).
    for h in inherit {
        // SAFETY: FFI boundary; `h` is a valid handle owned above.
        if unsafe { SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }

    let job = new_job(s.limits)?;
    let attrs = AttributeList::new(&inherit, s.container)?;
    // SAFETY: all-zero is valid for this plain C struct.
    let mut si: STARTUPINFOEXW = unsafe { std::mem::zeroed() };
    si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
    si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    si.StartupInfo.hStdInput = inherit[0];
    si.StartupInfo.hStdOutput = inherit[1];
    si.StartupInfo.hStdError = inherit[1];
    si.lpAttributeList = attrs.ptr();

    let app = wide(s.exec.as_os_str());
    let mut cmdline = command_line(s.exec.as_os_str(), s.args);
    let mut vars = s.vars;
    // Starting a process in an AppContainer looks up the container's
    // folder under %LOCALAPPDATA% of the new environment (CreateProcessW
    // fails with ERROR_ENVVAR_NOT_FOUND without it; seen in CI).
    if s.container.is_some()
        && !vars
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case("LOCALAPPDATA"))
    {
        if let Some(v) = std::env::var_os("LOCALAPPDATA") {
            vars.push(("LOCALAPPDATA".into(), v));
        }
    }
    let env = environment(s.work, &vars);
    let dir = wide(s.work.as_os_str());
    // SAFETY: all-zero is a valid PROCESS_INFORMATION out-value.
    let mut pi: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: FFI boundary; every string is NUL-terminated UTF-16 that
    // outlives the call, `cmdline` is writable as the API requires, the
    // environment block is double-NUL-terminated, and `si` carries a valid
    // attribute list.
    let ok = unsafe {
        CreateProcessW(
            app.as_ptr(),
            cmdline.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
            EXTENDED_STARTUPINFO_PRESENT
                | CREATE_UNICODE_ENVIRONMENT
                | CREATE_SUSPENDED
                | CREATE_NO_WINDOW,
            env.as_ptr().cast(),
            dir.as_ptr(),
            &si.StartupInfo,
            &mut pi,
        )
    };
    drop(attrs);
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: CreateProcessW returned fresh handles that we now own.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(pi.hProcess),
            OwnedHandle::from_raw_handle(pi.hThread),
        )
    };
    // SAFETY: FFI boundary; both handles are valid.
    if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) } == 0 {
        let e = io::Error::last_os_error();
        // SAFETY: as above; the process never ran (it is suspended).
        unsafe { TerminateProcess(process.as_raw_handle(), KILLED) };
        return Err(e);
    }
    // SAFETY: FFI boundary; the thread handle is valid.
    if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
        let e = io::Error::last_os_error();
        // SAFETY: as above.
        unsafe { TerminateJobObject(job.as_raw_handle(), KILLED) };
        return Err(e);
    }
    Ok(Group {
        pid: pi.dwProcessId,
        process: Arc::new(process),
        job: Arc::new(job),
    })
}

/// A Job object whose processes die with it and do not show crash dialogs
/// (an unhandled exception ends the process, as a crash should).
fn new_job(limits: &super::limits::Prepared) -> io::Result<OwnedHandle> {
    // SAFETY: FFI boundary; no attributes, no name.
    let h = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if h.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `h` is a fresh handle owned by nobody else.
    let job = unsafe { OwnedHandle::from_raw_handle(h) };
    // SAFETY: an all-zero limit struct is a valid value.
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    let (limit_flags, memory, processes) = super::limits::job_limits(limits);
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION
        | limit_flags;
    info.BasicLimitInformation.ActiveProcessLimit = processes;
    info.JobMemoryLimit = memory;
    // SAFETY: FFI boundary; `info` is valid for its size.
    let ok = unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    super::limits::attach(limits, job.as_raw_handle())?;
    Ok(job)
}

/// The spawn's attribute list: `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` and,
/// for a sandboxed plugin, `PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES`
/// (its AppContainer). Everything the attributes point to must stay valid
/// until `CreateProcessW` returns, so it is kept here.
struct AttributeList {
    buf: Vec<usize>,
    _handles: Box<[HANDLE]>,
    _caps: Option<(
        Box<SECURITY_CAPABILITIES>,
        Vec<SID_AND_ATTRIBUTES>,
        Container,
    )>,
}

impl AttributeList {
    fn new(handles: &[HANDLE], container: Option<&Container>) -> io::Result<Self> {
        let count = 1 + u32::from(container.is_some());
        let mut size = 0usize;
        // SAFETY: FFI boundary; the size query with a null list is documented
        // to fail with ERROR_INSUFFICIENT_BUFFER and set `size`.
        unsafe { InitializeProcThreadAttributeList(std::ptr::null_mut(), count, 0, &mut size) };
        // usize-aligned storage, as the opaque list holds pointers.
        let mut buf = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
        let list: LPPROC_THREAD_ATTRIBUTE_LIST = buf.as_mut_ptr().cast();
        // SAFETY: `buf` holds at least `size` bytes.
        if unsafe { InitializeProcThreadAttributeList(list, count, 0, &mut size) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let handles: Box<[HANDLE]> = handles.into();
        let caps = container.map(|c| {
            let c = c.clone();
            let mut list = c.capability_list();
            let sc = Box::new(SECURITY_CAPABILITIES {
                AppContainerSid: c.sid.as_psid(),
                Capabilities: if list.is_empty() {
                    std::ptr::null_mut()
                } else {
                    list.as_mut_ptr()
                },
                CapabilityCount: list.len() as u32,
                Reserved: 0,
            });
            (sc, list, c)
        });
        // Deleted on drop from here on, whatever fails below.
        let me = Self {
            buf,
            _handles: handles,
            _caps: caps,
        };
        // SAFETY: `list` is initialized; the handle array lives in `me`.
        let ok = unsafe {
            UpdateProcThreadAttribute(
                me.ptr(),
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                me._handles.as_ptr().cast(),
                std::mem::size_of_val(&*me._handles),
                std::ptr::null_mut(),
                std::ptr::null(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if let Some((sc, _, _)) = &me._caps {
            // SAFETY: as above; `sc` and what it points to live in `me`.
            let ok = unsafe {
                UpdateProcThreadAttribute(
                    me.ptr(),
                    0,
                    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize,
                    (&**sc as *const SECURITY_CAPABILITIES).cast(),
                    std::mem::size_of::<SECURITY_CAPABILITIES>(),
                    std::ptr::null_mut(),
                    std::ptr::null(),
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(me)
    }

    fn ptr(&self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.buf.as_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        // SAFETY: the list was initialized in `new`.
        unsafe { DeleteProcThreadAttributeList(self.ptr()) };
    }
}

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

/// The command line `exec args...`, quoted the way the Microsoft C runtime
/// (and Rust's `std::env::args`) splits it.
pub fn command_line(exec: &OsStr, args: &[String]) -> Vec<u16> {
    let mut out = Vec::new();
    quote(exec, &mut out);
    for a in args {
        out.push(u16::from(b' '));
        quote(OsStr::new(a), &mut out);
    }
    out.push(0);
    out
}

fn quote(arg: &OsStr, out: &mut Vec<u16>) {
    let w: Vec<u16> = arg.encode_wide().collect();
    let needs = w.is_empty()
        || w.iter()
            .any(|&c| c == u16::from(b' ') || c == u16::from(b'\t') || c == u16::from(b'"'));
    if !needs {
        out.extend_from_slice(&w);
        return;
    }
    out.push(u16::from(b'"'));
    let mut backslashes = 0usize;
    for &c in &w {
        if c == u16::from(b'\\') {
            backslashes += 1;
            continue;
        }
        if c == u16::from(b'"') {
            // Backslashes before a quote are doubled, plus one for the quote.
            out.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2 + 1));
        } else {
            out.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes));
        }
        backslashes = 0;
        out.push(c);
    }
    // Backslashes before the closing quote are doubled.
    out.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2));
    out.push(u16::from(b'"'));
}

/// The plugin's environment block: `SystemRoot` (many system DLLs need
/// it), a `PATH` of the system folders, the work folder as `TEMP`, `TMP`
/// and `USERPROFILE`, then `vars`. Sorted case-insensitively, as Windows
/// expects, and double-NUL-terminated.
pub fn environment(work: &Path, vars: &[(String, OsString)]) -> Vec<u16> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| OsString::from(r"C:\Windows"));
    let mut path = root.clone();
    path.push(r"\System32;");
    path.push(&root);
    let mut all: Vec<(String, OsString)> = vec![
        ("SystemRoot".into(), root),
        ("PATH".into(), path),
        ("TEMP".into(), work.into()),
        ("TMP".into(), work.into()),
        ("USERPROFILE".into(), work.into()),
    ];
    for (k, v) in vars {
        all.retain(|(n, _)| !n.eq_ignore_ascii_case(k));
        all.push((k.clone(), v.clone()));
    }
    all.sort_by_key(|(k, _)| k.to_ascii_uppercase());
    let mut out = Vec::new();
    for (k, v) in &all {
        out.extend(OsStr::new(k).encode_wide());
        out.push(u16::from(b'='));
        out.extend(v.encode_wide());
        out.push(0);
    }
    out.push(0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(w: &[u16]) -> String {
        String::from_utf16_lossy(&w[..w.len() - 1])
    }

    #[test]
    fn quoting_follows_the_c_runtime_rules() {
        let args = [
            "plain".to_string(),
            "with space".into(),
            String::new(),
            r#"a"b"#.into(),
            r"trail\ ing\".into(),
        ];
        assert_eq!(
            s(&command_line(OsStr::new(r"C:\p\x.exe"), &args)),
            r#"C:\p\x.exe plain "with space" "" "a\"b" "trail\ ing\\""#
        );
    }

    #[test]
    fn environment_is_sorted_and_overridable() {
        let env = environment(
            Path::new(r"C:\w"),
            &[("temp".into(), "X".into()), ("A".into(), "1".into())],
        );
        let text = String::from_utf16_lossy(&env);
        let names: Vec<&str> = text
            .split('\0')
            .filter(|e| !e.is_empty())
            .map(|e| e.split('=').next().unwrap())
            .collect();
        assert_eq!(
            names,
            ["A", "PATH", "SystemRoot", "temp", "TMP", "USERPROFILE"]
        );
        assert!(text.ends_with("\0\0"));
    }
}

/// Linux user namespaces have no Windows counterpart.
#[derive(Debug, Clone)]
pub struct UserNs;

impl UserNs {
    pub fn probe() -> Option<Self> {
        None
    }
}

/// Sleeps of the embedded host thread that end early on a plugin exit
/// (a process handle per plugin) or a request (an auto-reset event), with
/// `WaitForMultipleObjects` (faz-7/02 on macOS, faz-7/03 here).
pub struct Waker {
    event: OwnedHandle,
}

// SAFETY: an event handle may be signalled and waited on from any thread.
unsafe impl Send for Waker {}
// SAFETY: as for Send above.
unsafe impl Sync for Waker {}

/// Handles one `WaitForMultipleObjects` call can take (the event is one).
const WAIT_MAX: usize = 64;

impl Waker {
    pub fn new() -> io::Result<Self> {
        use windows_sys::Win32::System::Threading::CreateEventW;
        // SAFETY: auto-reset, initially unsignalled, unnamed event; a
        // non-null result is a handle we own.
        let h = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if h.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            // SAFETY: `h` is a fresh event handle we own; checked non-null above.
            event: unsafe { OwnedHandle::from_raw_handle(h as _) },
        })
    }

    /// Ends the current or next [`wait`](Self::wait) early.
    pub fn wake(&self) {
        use windows_sys::Win32::System::Threading::SetEvent;
        // SAFETY: the event handle is open for the life of `self`.
        unsafe { SetEvent(self.event.as_raw_handle() as HANDLE) };
    }

    /// Waits up to `timeout` for an exit of one of `pids` or a wake-up. A
    /// pid that cannot be opened, or more plugins than one wait can take,
    /// shortens the wait to `fallback`, so no exit is slept past. The
    /// supervisor keeps each child's handle open, so a pid is not reused
    /// while it is still listed here.
    pub fn wait(&self, pids: &[u32], timeout: Duration, fallback: Duration) {
        use windows_sys::Win32::System::Threading::{
            OpenProcess, WaitForMultipleObjects, PROCESS_SYNCHRONIZE,
        };
        let mut timeout = timeout;
        let mut procs: Vec<OwnedHandle> = Vec::with_capacity(pids.len().min(WAIT_MAX - 1));
        for &pid in pids {
            if procs.len() == WAIT_MAX - 1 {
                timeout = timeout.min(fallback);
                break;
            }
            // SAFETY: plain call; a non-null result is a handle we own.
            let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
            if h.is_null() {
                timeout = timeout.min(fallback);
            } else {
                // SAFETY: `h` was just opened and is owned by nobody else.
                procs.push(unsafe { OwnedHandle::from_raw_handle(h as _) });
            }
        }
        let mut handles: Vec<HANDLE> = vec![self.event.as_raw_handle() as HANDLE];
        handles.extend(procs.iter().map(|h| h.as_raw_handle() as HANDLE));
        let ms = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
        // SAFETY: every handle stays open until after the call returns.
        unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, ms) };
    }
}
