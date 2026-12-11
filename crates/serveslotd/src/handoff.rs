//! The runtime's own update on Windows (faz-3/06c, D-042). A running
//! executable cannot be replaced and there is no `execve`, so with
//! `--runtime-root` the process the service (or a console) started is a
//! launcher: it runs `<root>/serveslotd/<current>/serveslotd.exe run ...` as
//! a child, in a job object that ends the child with the launcher. The
//! child runs the plugins. When it switches versions (a new `current`, or a
//! rollback at start) it stops its plugins and exits with [`HANDOFF_EXIT`];
//! the launcher starts whatever `current` names then. Any other exit of
//! the child ends the launcher with an error, so the service manager's
//! failure actions start it again and the next child finds its failed
//! trial and rolls back (selfupdate). The launcher asks the child to stop
//! through an inherited event ([`STOP_EVENT_ENV`]).

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serveslot_core::install;
use serveslot_core::selfupdate;
use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, SetEvent, WaitForSingleObject, INFINITE,
};

/// Exit code of a child that hands over to the version `current` names.
pub const HANDOFF_EXIT: i32 = 75;
/// Handle value (decimal) of the event a launched child stops on.
pub const STOP_EVENT_ENV: &str = "SERVESLOT_STOP_EVENT";
/// File the launched child appends its runtime messages to (the service's
/// `serveslotd.log`); unset in a console, where stderr is shared.
pub const LOG_FILE_ENV: &str = "SERVESLOT_LOG_FILE";

/// True in a child started by a launcher.
pub fn is_child() -> bool {
    std::env::var_os(STOP_EVENT_ENV).is_some()
}

/// In a launched child: sets `stop` once the launcher signals the event.
#[allow(unsafe_code)]
pub fn watch_stop_event(stop: std::sync::Arc<AtomicBool>) {
    let Some(v) = std::env::var(STOP_EVENT_ENV)
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
    else {
        return;
    };
    std::thread::spawn(move || {
        // SAFETY: FFI boundary; the launcher put this inheritable event's
        // value in our environment; waiting on a stale value just fails.
        unsafe { WaitForSingleObject(v as HANDLE, INFINITE) };
        stop.store(true, Ordering::SeqCst);
    });
}

/// The binary the version `current` names under `root`, if any.
pub fn current_bin(root: &Path) -> Option<PathBuf> {
    let slot = root.join(selfupdate::NAME);
    let v = install::read_link(&slot, install::CURRENT)?;
    Some(slot.join(v).join(selfupdate::bin_name()))
}

#[allow(unsafe_code)]
fn handle_result(h: HANDLE) -> std::io::Result<OwnedHandle> {
    if h.is_null() {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: FFI boundary; a fresh handle nobody else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}

/// A job that kills its processes when the launcher's handle closes.
#[allow(unsafe_code)]
fn kill_on_close_job() -> std::io::Result<OwnedHandle> {
    // SAFETY: FFI boundary; unnamed job, default security.
    let job = handle_result(unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) })?;
    // SAFETY: all-zero is valid for this plain C struct.
    let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
    info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    // SAFETY: FFI boundary; a valid job and a struct of the stated size.
    let ok = unsafe {
        SetInformationJobObject(
            job.as_raw_handle() as HANDLE,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(job)
}

/// `serveslotd run ...` with this process's arguments (`service run` is
/// a launcher's own entry; the child is a plain `run`).
fn child_args() -> Vec<std::ffi::OsString> {
    let mut args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|a| a == "service") {
        args.remove(0);
    }
    args
}

#[allow(unsafe_code)]
fn spawn(
    bin: &Path,
    event: &OwnedHandle,
    job: &OwnedHandle,
    log_file: Option<&Path>,
) -> std::io::Result<Child> {
    let mut cmd = Command::new(bin);
    cmd.args(child_args())
        .env(STOP_EVENT_ENV, (event.as_raw_handle() as usize).to_string());
    if let Some(f) = log_file {
        cmd.env(LOG_FILE_ENV, f);
    }
    let child = cmd.spawn()?;
    // SAFETY: FFI boundary; valid job and process handles.
    let ok = unsafe {
        AssignProcessToJobObject(
            job.as_raw_handle() as HANDLE,
            child.as_raw_handle() as HANDLE,
        )
    };
    if ok == 0 {
        let e = std::io::Error::last_os_error();
        let mut child = child;
        let _ = child.kill();
        let _ = child.wait();
        return Err(e);
    }
    Ok(child)
}

/// Runs `first`, then each version a child hands over to, until a child
/// exits otherwise or `stop` is set (the child is asked to stop and
/// waited for). Returns that child's exit code; an error only when `first`
/// could not be started.
#[allow(unsafe_code)]
pub fn launch(
    first: &Path,
    root: &Path,
    stop: &AtomicBool,
    log_file: Option<&Path>,
    log: &mut dyn FnMut(&str),
) -> Result<i32, String> {
    // SAFETY: FFI boundary; an unnamed manual-reset event, not signaled.
    let event = handle_result(unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) })
        .map_err(|e| format!("stop event: {e}"))?;
    // SAFETY: FFI boundary; makes our own event inheritable by the child.
    unsafe {
        SetHandleInformation(
            event.as_raw_handle() as HANDLE,
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        )
    };
    let job = kill_on_close_job().map_err(|e| format!("job object: {e}"))?;
    let mut bin = first.to_path_buf();
    let mut first_start = true;
    loop {
        let mut child = match spawn(&bin, &event, &job, log_file) {
            Ok(c) => c,
            Err(e) if first_start => return Err(format!("{}: {e}", bin.display())),
            Err(e) => {
                log(&format!("cannot start {}: {e}", bin.display()));
                return Ok(1);
            }
        };
        first_start = false;
        log(&format!("launched {} (pid {})", bin.display(), child.id()));
        let mut asked: Option<Instant> = None;
        let code = loop {
            if let Ok(Some(st)) = child.try_wait() {
                break st.code().unwrap_or(1);
            }
            if stop.load(Ordering::SeqCst) && asked.is_none() {
                // SAFETY: FFI boundary; our own event.
                unsafe { SetEvent(event.as_raw_handle() as HANDLE) };
                asked = Some(Instant::now());
            }
            if asked.is_some_and(|t| t.elapsed() > Duration::from_secs(30)) {
                let _ = child.kill();
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        if code != HANDOFF_EXIT || stop.load(Ordering::SeqCst) {
            return Ok(code);
        }
        match current_bin(root) {
            Some(b) => bin = b,
            None => {
                log("handover requested but no current runtime version");
                return Ok(1);
            }
        }
    }
}
