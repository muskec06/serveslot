//! The plugin's process group on Linux and macOS (faz-3/02c): every plugin
//! runs in its own session, and the group is the plugin. Windows has the
//! same API on a Job object (`platform::windows::child::Group`).

use rustix::process::{Pid, Signal, WaitOptions};

use crate::supervisor::Exit;

/// A running plugin: its main process, which leads its process group.
/// Clone, not Copy, as on Windows (where it owns handles).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group(Pid);

impl Group {
    pub fn from_child(child: &std::process::Child) -> Self {
        Self(Pid::from_child(child))
    }

    /// The group id (= the main process id).
    pub fn pgid(&self) -> Pid {
        self.0
    }

    pub fn pid(&self) -> u32 {
        self.0.as_raw_nonzero().get() as u32
    }

    /// Asks every member to stop (SIGTERM).
    pub fn terminate(&self) {
        let _ = rustix::process::kill_process_group(self.0, Signal::TERM);
    }

    /// Kills every member (SIGKILL).
    pub fn kill(&self) {
        let _ = rustix::process::kill_process_group(self.0, Signal::KILL);
    }

    /// Reaps whatever has exited in the group without blocking. Returns
    /// `None` when the group has no members left, otherwise `Some(exit of
    /// the main process)` (inner `None` while it runs, or when `main` is
    /// false).
    pub fn reap(&self, main: bool) -> Option<Option<Exit>> {
        let mut main_exit = None;
        loop {
            match rustix::process::waitpgid(self.0, WaitOptions::NOHANG) {
                Ok(Some((pid, st))) => {
                    if main && pid == self.0 {
                        main_exit = Some(match st.terminating_signal() {
                            Some(sig) => Exit::Signal(sig),
                            None => Exit::Code(st.exit_status().unwrap_or(-1)),
                        });
                    }
                }
                Ok(None) => return Some(main_exit),
                Err(rustix::io::Errno::INTR) => {}
                // ECHILD: nothing of ours is left in this group.
                Err(_) => return main_exit.map(Some),
            }
        }
    }

    /// Blocks until one member is reaped; false when none are left.
    pub fn reap_blocking(&self) -> bool {
        loop {
            match rustix::process::waitpgid(self.0, WaitOptions::empty()) {
                Ok(_) => return true,
                Err(rustix::io::Errno::INTR) => {}
                Err(_) => return false,
            }
        }
    }
}
