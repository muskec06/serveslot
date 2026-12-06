//! Windows stand-in for the systemd and launchd integrations: no readiness
//! protocol, watchdog or system log hook. Plugin output still goes to each
//! plugin's `plugin.log`. The Windows service (and the event log) comes
//! with faz-3/06.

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
    None
}
