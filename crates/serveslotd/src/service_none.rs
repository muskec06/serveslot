//! Windows stand-in for the systemd and launchd integrations: no readiness
//! protocol or watchdog (the service is in [`crate::winservice`]). The
//! system log hook is the event log, with `SERVESLOT_EVENTLOG=1`.

use std::io;
use std::time::Duration;

use serveslot_core::logfile::LineSink;

/// Nothing to notify.
pub fn notify(_state: &str) -> io::Result<()> {
    Ok(())
}

pub fn watchdog_interval() -> Option<Duration> {
    None
}

pub fn journal_sink() -> Option<LineSink> {
    None
}

pub fn syslog_sink() -> Option<LineSink> {
    crate::winservice::env_sink()
}
