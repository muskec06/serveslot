//! Windows side of the OS helpers (faz-3/07a): QueryPerformanceCounter
//! clock, GetProcessTimes CPU time, peak working set, named pipes, handle
//! inheritance, a kill-on-close job for the producer, socket buffers.

use std::ffi::c_void;
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{
    SetHandleInformation, FILETIME, GENERIC_WRITE, HANDLE, HANDLE_FLAG_INHERIT,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Networking::WinSock::{
    setsockopt, SOCKET, SOL_SOCKET, SO_RCVBUF, SO_SNDBUF,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows_sys::Win32::System::WindowsProgramming::QueryProcessCycleTime;

use super::{sockbuf, Usage};
use serveslot_proto::os::OwnedFd;

/// Default named pipe buffer: 64 KiB, the Linux pipe default (D-031 style
/// "default" row); `SERVESLOT_BENCH_SOCKBUF` enlarges it like the sockets.
pub const PIPE_DEFAULT_BUF: u32 = 64 << 10;

/// QueryPerformanceCounter in ns (system-wide: comparable across processes).
#[allow(unsafe_code)]
pub fn now_ns() -> u64 {
    static FREQ: OnceLock<u64> = OnceLock::new();
    let freq = *FREQ.get_or_init(|| {
        let mut f = 0i64;
        // SAFETY: FFI boundary; writes one i64. Never fails on XP and later.
        unsafe { QueryPerformanceFrequency(&mut f) };
        f.max(1) as u64
    });
    let mut c = 0i64;
    // SAFETY: as above.
    unsafe { QueryPerformanceCounter(&mut c) };
    (c as u128 * 1_000_000_000 / freq as u128) as u64
}

fn secs(t: FILETIME) -> f64 {
    ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) as f64 / 1e7
}

/// CPU time (user, kernel) and peak working set of this process.
#[allow(unsafe_code)]
pub fn usage() -> Usage {
    let z = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut c, mut e, mut k, mut u) = (z, z, z, z);
    // SAFETY: FFI boundary; the pseudo handle of this process and four
    // FILETIMEs on our stack.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u) };
    // SAFETY: FFI boundary; a zeroed struct with its size in `cb`.
    let mut m: PROCESS_MEMORY_COUNTERS = unsafe { std::mem::zeroed() };
    m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    // SAFETY: as above.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.cb) };
    Usage {
        user_s: secs(u),
        sys_s: secs(k),
        maxrss_kb: m.PeakWorkingSetSize as u64 / 1024,
    }
}

/// CPU cycles this process used, all threads (exact; CPU times are ticks).
#[allow(unsafe_code)]
pub fn cycles() -> Option<u64> {
    let mut c = 0u64;
    // SAFETY: FFI boundary; the pseudo handle of this process, one u64.
    (unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut c) } != 0).then_some(c)
}

#[allow(unsafe_code)]
fn owned(h: HANDLE) -> io::Result<OwnedFd> {
    if h.is_null() || h == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a fresh handle nobody else owns.
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// A one-way byte-mode named pipe, local clients only: (read end, write
/// end), neither inheritable. Buffers: [`PIPE_DEFAULT_BUF`] or
/// `SERVESLOT_BENCH_SOCKBUF`.
#[allow(unsafe_code)]
pub fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = wide(&format!(
        r"\\.\pipe\serveslot-bench-{}-{n}-{:x}",
        std::process::id(),
        now_ns()
    ));
    let buf = sockbuf().map_or(PIPE_DEFAULT_BUF, |b| b as u32);
    // SAFETY: FFI boundary; NUL-terminated name, default security (not
    // inheritable), one instance.
    let server = owned(unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            buf,
            buf,
            0,
            std::ptr::null(),
        )
    })?;
    // SAFETY: FFI boundary; opens the client end of the instance above.
    let client = owned(unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE,
            0,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    })?;
    // SAFETY: FFI boundary; the client is already connected, so this
    // returns at once (ERROR_PIPE_CONNECTED).
    unsafe { ConnectNamedPipe(server.as_raw_handle() as HANDLE, std::ptr::null_mut()) };
    Ok((server, client))
}

/// The handle made inheritable, so the child process gets it.
#[allow(unsafe_code)]
pub fn inheritable(fd: OwnedFd) -> io::Result<OwnedFd> {
    // SAFETY: FFI boundary; our own valid handle.
    let ok = unsafe {
        SetHandleInformation(
            fd.as_raw_handle() as HANDLE,
            HANDLE_FLAG_INHERIT,
            HANDLE_FLAG_INHERIT,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd)
}

/// The handle value, decimal (as `serveslot_sdk::map::inherited_fd` reads it).
pub fn raw(fd: &OwnedFd) -> String {
    (fd.as_raw_handle() as usize).to_string()
}

/// On Windows the consumer binds its producer with [`bind_child`].
pub fn die_with_parent() {}

/// Puts the producer in a kill-on-close job held by this (consumer)
/// process, so a failed consumer never leaves it blocked forever.
#[allow(unsafe_code)]
pub fn bind_child(child: &std::process::Child) {
    static JOB: OnceLock<usize> = OnceLock::new();
    let job = *JOB.get_or_init(|| {
        // SAFETY: FFI boundary; unnamed job, default security.
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return 0;
        }
        // SAFETY: zeroed plain-data struct.
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: FFI boundary; a valid job and a struct of the stated size.
        unsafe {
            SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
        };
        // The handle stays open for the life of the process on purpose.
        job as usize
    });
    if job != 0 {
        // SAFETY: FFI boundary; valid job and process handles.
        unsafe { AssignProcessToJobObject(job as HANDLE, child.as_raw_handle() as HANDLE) };
    }
}

/// Sets SO_SNDBUF/SO_RCVBUF to `SERVESLOT_BENCH_SOCKBUF` when set.
#[allow(unsafe_code)]
pub fn set_socket_buffers(s: SOCKET) -> io::Result<()> {
    let Some(n) = sockbuf() else {
        return Ok(());
    };
    let v = n as i32;
    for opt in [SO_SNDBUF, SO_RCVBUF] {
        // SAFETY: FFI boundary; a valid socket and a 4-byte option value.
        let r = unsafe {
            setsockopt(
                s,
                SOL_SOCKET,
                opt,
                &v as *const i32 as *const u8,
                std::mem::size_of::<i32>() as i32,
            )
        };
        if r != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
