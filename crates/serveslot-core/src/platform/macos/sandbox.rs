//! macOS sandbox: a Seatbelt profile per plugin (see
//! [`crate::platform::seatbelt`]), applied by starting the plugin through
//! `/usr/bin/sandbox-exec -p <profile> -- <exec> ...`. sandbox-exec applies
//! the profile to itself and then `exec`s the plugin (same pid), so nothing
//! has to run between fork and exec in our process, where Seatbelt's
//! profile compiler (which allocates) would not be safe. sandbox-exec and
//! SBPL are deprecated/undocumented but still the mechanism Apple's own
//! tools use; if it disappears, [`probe`] reports it and `strict` plugins
//! refuse to start (D-029).

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// What the system offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Support {
    /// `sandbox-exec` applies a deny-by-default profile.
    pub seatbelt: bool,
}

impl Support {
    /// The first missing feature, if any (a `strict` plugin will not start).
    pub fn missing(self) -> Option<&'static str> {
        (!self.seatbelt).then_some("Seatbelt (sandbox-exec)")
    }

    pub fn files(self) -> bool {
        self.seatbelt
    }

    pub fn net(self) -> bool {
        self.seatbelt
    }

    /// Seatbelt filters operations, not arbitrary system calls; calls such
    /// as chroot or mount stay governed by the user's privileges.
    pub fn syscalls(self) -> bool {
        false
    }

    pub fn warnings(self) -> Vec<String> {
        if self.seatbelt {
            Vec::new()
        } else {
            vec!["Seatbelt (sandbox-exec) unavailable: plugins can read and write any file their user can (strict plugins will not start)".into()]
        }
    }

    pub fn json_fields(self) -> String {
        format!("\"seatbelt\": {}", self.seatbelt)
    }
}

/// One plugin's file and network allowances.
#[derive(Debug, Clone, Default)]
pub struct Rules {
    /// `<plugin>:<work folder>`: names the plugin's sandbox profile where
    /// the system has one (Windows AppContainer); unused here.
    pub name: String,
    /// Directories that may only be listed (no file in them opened).
    pub list: Vec<PathBuf>,
    pub read: Vec<PathBuf>,
    pub write: Vec<PathBuf>,
    /// Allow IP networking.
    pub net: bool,
}

/// System locations every program may read and execute from (`/etc` is
/// `/private/etc`). The profile also lets `/` itself be read: without it
/// dyld aborts every program (SIGABRT, no output; measured in CI).
pub const SYSTEM_READ: [&str; 9] = [
    "/usr",
    "/bin",
    "/sbin",
    "/System",
    "/Library",
    "/private/etc",
    "/private/var/db/timezone",
    "/opt",
    "/dev/fd",
];

/// Device nodes a plugin may read and write by path.
pub const DEV_RW: [&str; 5] = [
    "/dev/null",
    "/dev/zero",
    "/dev/random",
    "/dev/urandom",
    "/dev/tty",
];

/// The profile for one plugin, or nothing when the sandbox is off.
#[derive(Debug, Default)]
pub struct Prepared {
    pub profile: Option<String>,
}

impl Prepared {
    pub fn build(support: Support, rules: &Rules) -> io::Result<Self> {
        let resolve = |p: &Path| std::fs::canonicalize(p).ok();
        Ok(Self {
            profile: support.seatbelt.then(|| {
                crate::platform::seatbelt::profile(
                    &rules.list,
                    &rules.read,
                    &rules.write,
                    rules.net,
                    &resolve,
                )
            }),
        })
    }

    /// The command that starts `exec` inside the profile.
    pub fn command(&self, exec: &Path) -> Command {
        match &self.profile {
            Some(p) => {
                let mut c = Command::new(SANDBOX_EXEC);
                c.arg("-p").arg(p).arg("--").arg(exec);
                c
            }
            None => Command::new(exec),
        }
    }

    /// Nothing to do in the forked child: sandbox-exec applies the profile.
    pub fn apply(&self) -> io::Result<()> {
        Ok(())
    }
}

/// Does `sandbox-exec` work here? Runs `/usr/bin/true` under a
/// deny-by-default profile that allows only what `true` needs.
pub fn probe() -> Support {
    Support {
        seatbelt: try_seatbelt().is_ok(),
    }
}

/// [`probe`] with the reason when it fails (profile and sandbox-exec output).
pub fn try_seatbelt() -> Result<(), String> {
    let rules = Rules {
        list: vec![],
        read: SYSTEM_READ.iter().map(PathBuf::from).collect(),
        write: vec![],
        net: false,
        ..Rules::default()
    };
    let p = Prepared::build(Support { seatbelt: true }, &rules).map_err(|e| e.to_string())?;
    let out = p
        .command(Path::new("/usr/bin/true"))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("{SANDBOX_EXEC}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{}: {}\nprofile:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim(),
            p.profile.unwrap_or_default()
        ))
    }
}

/// A removed plugin's sandbox leaves nothing behind here (the Windows
/// sandbox deletes its AppContainer profile and ACL entries).
pub fn forget(_rules: &Rules) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn seatbelt_runs_a_program_under_a_deny_by_default_profile() {
        if let Err(why) = super::try_seatbelt() {
            panic!("{why}");
        }
    }
}
