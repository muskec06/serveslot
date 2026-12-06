//! Windows sandbox: not enforced yet. AppContainer comes with faz-3/04;
//! until then [`Support::missing`] names it, so `strict` plugins refuse to
//! start and the others run with the runtime user's rights.

use std::io;
use std::path::PathBuf;

/// What the system offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Support {
    /// Plugins start inside an AppContainer (faz-3/04).
    pub appcontainer: bool,
}

impl Support {
    /// The first missing feature, if any (a `strict` plugin will not start).
    pub fn missing(self) -> Option<&'static str> {
        (!self.appcontainer).then_some("AppContainer (faz-3/04)")
    }

    pub fn files(self) -> bool {
        self.appcontainer
    }

    pub fn net(self) -> bool {
        self.appcontainer
    }

    pub fn syscalls(self) -> bool {
        false
    }

    pub fn warnings(self) -> Vec<String> {
        if self.appcontainer {
            Vec::new()
        } else {
            vec!["no sandbox on Windows yet (AppContainer: faz-3/04): plugins can read and write any file their user can (strict plugins will not start)".into()]
        }
    }

    pub fn json_fields(self) -> String {
        format!("\"appcontainer\": {}", self.appcontainer)
    }
}

/// One plugin's file and network allowances.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    pub list: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    pub net: bool,
}

/// System locations every program may read (filled in with AppContainer).
pub const SYSTEM_READ: [&str; 0] = [];

/// Device paths a plugin may read and write.
pub const DEV_RW: [&str; 0] = [];

/// Nothing to apply yet.
#[derive(Debug, Default)]
pub struct Prepared {}

impl Prepared {
    pub fn build(_support: Support, _rules: &Rules) -> io::Result<Self> {
        Ok(Self {})
    }
}

pub fn probe() -> Support {
    Support::default()
}
