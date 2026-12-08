//! Default folders. As root (a system service) Serveslot uses the
//! machine-wide folders; as any other user (a desktop session, `systemctl
//! --user`) it uses the XDG base directories of that user, so the same
//! commands work without root.
//!
//! | | system (root) | user |
//! | --- | --- | --- |
//! | slots | /var/lib/serveslot/slots | $XDG_DATA_HOME/serveslot/slots (~/.local/share) |
//! | state | /var/lib/serveslot/state | $XDG_STATE_HOME/serveslot (~/.local/state) |
//! | trusted keys | /etc/serveslot/trusted | $XDG_CONFIG_HOME/serveslot/trusted (~/.config), else the system folder |

use std::path::{Path, PathBuf};

use crate::package::{DEFAULT_ROOT, DEFAULT_TRUST_DIR};
use crate::DEFAULT_STATE_DIR;

/// The folders one serveslotd uses unless told otherwise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub slots: PathBuf,
    pub state: PathBuf,
    pub trust: PathBuf,
    /// True for a user's own folders (not root).
    pub user: bool,
}

impl Paths {
    /// The machine-wide folders.
    pub fn system() -> Self {
        Paths {
            slots: DEFAULT_ROOT.into(),
            state: DEFAULT_STATE_DIR.into(),
            trust: DEFAULT_TRUST_DIR.into(),
            user: false,
        }
    }

    /// A user's folders from the XDG variables (`get` reads one; empty or
    /// relative values are ignored, as the XDG specification says). `None`
    /// without a home folder.
    pub fn user_from(get: impl Fn(&str) -> Option<String>) -> Option<Self> {
        let abs = |k: &str| {
            get(k)
                .filter(|v| Path::new(v).is_absolute())
                .map(PathBuf::from)
        };
        let home = abs("HOME")?;
        let base = |k: &str, rel: &str| abs(k).unwrap_or_else(|| home.join(rel));
        let config = base("XDG_CONFIG_HOME", ".config").join("serveslot/trusted");
        Some(Paths {
            slots: base("XDG_DATA_HOME", ".local/share").join("serveslot/slots"),
            state: base("XDG_STATE_HOME", ".local/state").join("serveslot"),
            // A user who has not set up keys of their own trusts what the
            // machine trusts.
            trust: if config.is_dir() {
                config
            } else {
                DEFAULT_TRUST_DIR.into()
            },
            user: true,
        })
    }
}

/// Folders for this process: system ones as root (and on Windows), the
/// user's otherwise.
pub fn defaults() -> Paths {
    if cfg!(unix) && !serveslot_core::supervisor::is_root() {
        if let Some(p) = Paths::user_from(|k| std::env::var(k).ok()) {
            return p;
        }
    }
    Paths::system()
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| {
            vars.iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn user_folders_follow_xdg() {
        let p = Paths::user_from(env(&[("HOME", "/home/a")])).unwrap();
        assert_eq!(p.slots, Path::new("/home/a/.local/share/serveslot/slots"));
        assert_eq!(p.state, Path::new("/home/a/.local/state/serveslot"));
        assert!(p.user);
        let p = Paths::user_from(env(&[
            ("HOME", "/home/a"),
            ("XDG_DATA_HOME", "/d"),
            ("XDG_STATE_HOME", "/s"),
            ("XDG_CONFIG_HOME", "relative/ignored"),
        ]))
        .unwrap();
        assert_eq!(p.slots, Path::new("/d/serveslot/slots"));
        assert_eq!(p.state, Path::new("/s/serveslot"));
        // No ~/.config/serveslot/trusted: the machine's keys.
        assert_eq!(p.trust, Path::new(DEFAULT_TRUST_DIR));
    }

    #[test]
    fn user_keys_are_used_when_present() {
        let d = std::env::temp_dir().join(format!("serveslot-paths-{}", std::process::id()));
        std::fs::create_dir_all(d.join("serveslot/trusted")).unwrap();
        let cfg = d.to_string_lossy().to_string();
        let p = Paths::user_from(env(&[("HOME", "/home/a"), ("XDG_CONFIG_HOME", &cfg)])).unwrap();
        assert_eq!(p.trust, d.join("serveslot/trusted"));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_home_means_no_user_folders() {
        assert!(Paths::user_from(env(&[])).is_none());
        assert!(Paths::user_from(env(&[("HOME", "")])).is_none());
    }
}
