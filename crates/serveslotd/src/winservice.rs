//! Windows service integration (faz-3/06a): `serveslotd service run ...`
//! is the entry point the Service Control Manager starts. It reports
//! RUNNING, runs the plugins like `serveslotd run`, and on STOP or SHUTDOWN
//! sets the stop flag; the plugins are stopped and STOPPED is reported.
//! Restarting a crashed serveslotd is the SCM's failure actions
//! (`sc.exe failure`); plugins of the dead process end with their job
//! objects (D-035).
//!
//! Plugin output lines go to the Application event log, source
//! `Serveslot`, one event per line as `<plugin>: <line>` (always in the
//! service; with `SERVESLOT_EVENTLOG=1` otherwise). Runtime messages go to
//! the event log (source `serveslotd`) and to `<state-dir>/serveslotd.log`.

use std::ffi::c_void;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

use serveslot_core::logfile::LineSink;
use windows_sys::Win32::System::EventLog::{
    RegisterEventSourceW, ReportEventW, EVENTLOG_ERROR_TYPE, EVENTLOG_INFORMATION_TYPE,
    REPORT_EVENT_TYPE,
};
use windows_sys::Win32::System::Services::{
    RegisterServiceCtrlHandlerExW, SetServiceStatus, StartServiceCtrlDispatcherW,
    SERVICE_ACCEPT_SHUTDOWN, SERVICE_ACCEPT_STOP, SERVICE_CONTROL_INTERROGATE,
    SERVICE_CONTROL_SHUTDOWN, SERVICE_CONTROL_STOP, SERVICE_RUNNING, SERVICE_STATUS,
    SERVICE_STATUS_CURRENT_STATE, SERVICE_STOPPED, SERVICE_STOP_PENDING, SERVICE_TABLE_ENTRYW,
    SERVICE_WIN32_OWN_PROCESS,
};

/// Environment variable that turns the event log line hook on outside the
/// service.
pub const EVENTLOG_ENV: &str = "SERVESLOT_EVENTLOG";

/// Event source of plugin output lines.
pub const PLUGIN_SOURCE: &str = "Serveslot";
/// Event source of the runtime's own messages.
pub const RUNTIME_SOURCE: &str = "serveslotd";

/// `ERROR_SERVICE_SPECIFIC_ERROR`: the exit code is in
/// `dwServiceSpecificExitCode`.
const SERVICE_SPECIFIC: u32 = 1066;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Event source handles, registered once per source name.
fn source(name: &'static str) -> usize {
    static SOURCES: OnceLock<Mutex<Vec<(&'static str, usize)>>> = OnceLock::new();
    let mut s = SOURCES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some((_, h)) = s.iter().find(|(n, _)| *n == name) {
        return *h;
    }
    let w = wide(name);
    // SAFETY: FFI boundary; `w` is NUL-terminated and outlives the call;
    // a null server name means this machine. An unregistered source logs
    // to the Application log.
    #[allow(unsafe_code)]
    let h = unsafe { RegisterEventSourceW(std::ptr::null(), w.as_ptr()) } as usize;
    s.push((name, h));
    h
}

/// Writes one event with `text` as its only string.
pub fn report(src: &'static str, kind: REPORT_EVENT_TYPE, text: &str) {
    let h = source(src);
    if h == 0 {
        return;
    }
    let w = wide(&text.replace('\0', " "));
    let strings = [w.as_ptr()];
    // SAFETY: FFI boundary; a registered event source handle, one valid
    // NUL-terminated string, no SID and no raw data. Thread-safe.
    #[allow(unsafe_code)]
    unsafe {
        ReportEventW(
            h as *mut c_void,
            kind,
            0,
            1,
            std::ptr::null_mut(),
            1,
            0,
            strings.as_ptr(),
            std::ptr::null(),
        )
    };
}

/// The plugin line hook writing to the event log.
pub fn eventlog_sink() -> LineSink {
    LineSink::new(|name, line| {
        report(
            PLUGIN_SOURCE,
            EVENTLOG_INFORMATION_TYPE,
            &format!("{name}: {line}"),
        )
    })
}

/// The hook when `SERVESLOT_EVENTLOG=1`, else `None`.
pub fn env_sink() -> Option<LineSink> {
    (std::env::var(EVENTLOG_ENV).as_deref() == Ok("1")).then(eventlog_sink)
}

/// What the service runs: the arguments of `serveslotd run`.
pub struct Job {
    pub dir: PathBuf,
    pub state_dir: Option<PathBuf>,
    pub runtime_root: Option<PathBuf>,
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);
static STATUS_HANDLE: AtomicUsize = AtomicUsize::new(0);
static EXIT: AtomicUsize = AtomicUsize::new(0);

fn set_status(state: SERVICE_STATUS_CURRENT_STATE, exit: u32) {
    let h = STATUS_HANDLE.load(Ordering::SeqCst);
    if h == 0 {
        return;
    }
    let accepted = if state == SERVICE_RUNNING {
        SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
    } else {
        0
    };
    let st = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: accepted,
        dwWin32ExitCode: if exit == 0 { 0 } else { SERVICE_SPECIFIC },
        dwServiceSpecificExitCode: exit,
        dwCheckPoint: 0,
        dwWaitHint: if state == SERVICE_STOP_PENDING {
            10_000
        } else {
            0
        },
    };
    // SAFETY: FFI boundary; the handle RegisterServiceCtrlHandlerExW gave
    // and a valid status struct.
    #[allow(unsafe_code)]
    unsafe {
        SetServiceStatus(h as *mut c_void, &st)
    };
}

/// # Safety
/// Called only by the service control manager, per its contract.
#[allow(unsafe_code)]
unsafe extern "system" fn handler(
    control: u32,
    _event: u32,
    _data: *mut c_void,
    _ctx: *mut c_void,
) -> u32 {
    match control {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            STOP.store(true, Ordering::SeqCst);
            set_status(SERVICE_STOP_PENDING, 0);
            0
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        // ERROR_CALL_NOT_IMPLEMENTED
        _ => 120,
    }
}

/// # Safety
/// Called only by the service control manager, per its contract.
#[allow(unsafe_code)]
unsafe extern "system" fn service_main(_argc: u32, _argv: *mut *mut u16) {
    let name = wide("serveslotd");
    // SAFETY: FFI boundary; the name is ignored for an own-process service,
    // the handler is a valid `extern "system"` function.
    let h =
        unsafe { RegisterServiceCtrlHandlerExW(name.as_ptr(), Some(handler), std::ptr::null()) };
    if h.is_null() {
        return;
    }
    STATUS_HANDLE.store(h as usize, Ordering::SeqCst);
    set_status(SERVICE_RUNNING, 0);
    let job = JOB.lock().unwrap_or_else(|e| e.into_inner()).take();
    let code = match job {
        Some(job) => run_job(job),
        None => 2,
    };
    EXIT.store(code as usize, Ordering::SeqCst);
    set_status(SERVICE_STOPPED, code);
}

/// A runtime message logger writing to the event log (source
/// `serveslotd`) and appending to `file`.
pub fn file_logger(file: &std::path::Path) -> impl FnMut(&str) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .ok();
    move |m: &str| {
        let kind = if m.starts_with("error") {
            EVENTLOG_ERROR_TYPE
        } else {
            EVENTLOG_INFORMATION_TYPE
        };
        report(RUNTIME_SOURCE, kind, m);
        if let Some(f) = f.as_mut() {
            let _ = writeln!(f, "serveslotd: {m}");
        }
    }
}

fn run_job(job: Job) -> u32 {
    let mut cfg = crate::server_config(job.state_dir);
    cfg.line_sink = Some(eventlog_sink());
    let _ = std::fs::create_dir_all(&cfg.state_dir);
    let file = cfg.state_dir.join("serveslotd.log");
    // A runtime launched from --runtime-root logs to the same file.
    std::env::set_var(crate::handoff::LOG_FILE_ENV, &file);
    let mut log = file_logger(&file);
    log(&format!("service started, pid {}", std::process::id()));
    match crate::run_with_runtime(&job.dir, cfg, &STOP, job.runtime_root.as_deref(), &mut log) {
        Ok(()) => 0,
        Err(errs) => {
            for e in errs {
                log(&format!("error: {e}"));
            }
            1
        }
    }
}

/// Hands this process to the Service Control Manager and runs `job` as
/// the service; returns the service's exit code once it stopped, or an
/// error when the process was not started by the SCM.
#[allow(unsafe_code)]
pub fn dispatch(job: Job) -> Result<u32, String> {
    *JOB.lock().unwrap_or_else(|e| e.into_inner()) = Some(job);
    let mut name = wide("serveslotd");
    let table = [
        SERVICE_TABLE_ENTRYW {
            lpServiceName: name.as_mut_ptr(),
            lpServiceProc: Some(service_main),
        },
        SERVICE_TABLE_ENTRYW::default(),
    ];
    // SAFETY: FFI boundary; a NULL-terminated table whose name outlives
    // the call (it blocks until the service stopped).
    let ok = unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
    if ok == 0 {
        return Err(format!(
            "not started by the Service Control Manager ({}); use `serveslotd run` in a console",
            std::io::Error::last_os_error()
        ));
    }
    Ok(EXIT.load(Ordering::SeqCst) as u32)
}
