//! macOS service integration (faz-2/06a). launchd has no readiness or
//! watchdog protocol: `KeepAlive` restarts serveslotd when it exits, and
//! its own output goes to the plist's `StandardErrorPath`. Plugin output
//! lines can additionally go to the unified log (`log show --predicate
//! 'process == "serveslotd"'`) through syslog(3), one message per line as
//! `<plugin>: <line>`; enabled with `SERVESLOT_SYSLOG=1`
//! (packaging/com.serveslot.serveslotd.plist sets it). Works on Linux too,
//! where syslog goes to the system logger.

use std::ffi::CString;

use serveslot_core::logfile::LineSink;

/// Environment variable that turns the syslog line hook on.
pub const SYSLOG_ENV: &str = "SERVESLOT_SYSLOG";

/// The line hook when `SERVESLOT_SYSLOG=1`, else `None`.
pub fn syslog_sink() -> Option<LineSink> {
    (std::env::var(SYSLOG_ENV).as_deref() == Ok("1")).then(|| LineSink::new(send))
}

/// One syslog message (notice level, so the unified log keeps it).
#[allow(unsafe_code)]
pub fn send(name: &str, line: &str) {
    let text = format!("{name}: {line}").replace('\0', " ");
    let Ok(msg) = CString::new(text) else { return };
    // SAFETY: a constant "%s" format with one NUL-terminated argument that
    // lives for the call; syslog is thread-safe.
    unsafe {
        libc::syslog(
            libc::LOG_NOTICE | libc::LOG_DAEMON,
            c"%s".as_ptr(),
            msg.as_ptr(),
        )
    };
}
