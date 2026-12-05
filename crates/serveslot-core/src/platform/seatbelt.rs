//! Seatbelt (SBPL) profile for one plugin, built from its manifest rules
//! (faz-2/04). All profile text is produced here, in one place: SBPL is not
//! documented by Apple, so its use is kept small and tested end to end on
//! macOS (`tests/sandbox.rs`).
//!
//! Model, as on Linux: deny by default; read/execute under the system
//! directories, the plugin's folder and executable and `needs.read`; full
//! access in its work dir and `needs.write`; listing only for `list`; no
//! network unless declared. File metadata (`stat`) stays readable
//! everywhere, which programs and the dynamic loader need; contents do not.
//! The root directory itself must be readable, or dyld aborts at start.

use std::path::{Path, PathBuf};

/// Mach services every program may look up (libSystem start-up, logging,
/// user lookups). Anything else is refused.
const MACH_SERVICES: [&str; 5] = [
    "com.apple.system.notification_center",
    "com.apple.system.logger",
    "com.apple.logd",
    "com.apple.diagnosticd",
    "com.apple.system.opendirectoryd.libinfo",
];

/// Extra services for a plugin with network access (name resolution).
const NET_MACH_SERVICES: [&str; 2] = ["com.apple.dnssd.service", "com.apple.trustd"];

/// SBPL string literal.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Seatbelt matches real paths (`/tmp` is `/private/tmp`, the temp dir is
/// under `/private/var`): resolve the longest existing ancestor and keep
/// the rest. Returns the path as given, too, when that differs.
pub fn spellings(p: &Path, resolve: &dyn Fn(&Path) -> Option<PathBuf>) -> Vec<PathBuf> {
    let mut tail = Vec::new();
    let mut cur = p.to_path_buf();
    let real = loop {
        if let Some(r) = resolve(&cur) {
            let mut r = r;
            for part in tail.iter().rev() {
                r.push(part);
            }
            break Some(r);
        }
        match (cur.file_name().map(|n| n.to_os_string()), cur.parent()) {
            (Some(name), Some(parent)) => {
                tail.push(name);
                cur = parent.to_path_buf();
            }
            _ => break None,
        }
    };
    let mut out = vec![p.to_path_buf()];
    if let Some(r) = real.filter(|r| r != p) {
        out.push(r);
    }
    out
}

/// One plugin's profile.
pub fn profile(
    list: &[PathBuf],
    read: &[PathBuf],
    write: &[PathBuf],
    net: bool,
    resolve: &dyn Fn(&Path) -> Option<PathBuf>,
) -> String {
    let filters = |paths: &[PathBuf], kind: &str| -> String {
        let mut f = String::new();
        for p in paths {
            for s in spellings(p, resolve) {
                f.push_str(&format!(" ({kind} {})", quote(&s.to_string_lossy())));
            }
        }
        f
    };
    let mut sb = String::from(
        "(version 1)\n\
         (deny default)\n\
         (allow process-fork)\n\
         (allow signal (target same-sandbox))\n\
         (allow process-info* (target same-sandbox))\n\
         (allow sysctl-read)\n\
         (allow file-read-metadata)\n\
         (allow file-read-data (literal \"/\"))\n",
    );
    sb.push_str("(allow mach-lookup");
    for s in MACH_SERVICES {
        sb.push_str(&format!(" (global-name {})", quote(s)));
    }
    sb.push_str(")\n");
    sb.push_str("(allow ipc-posix-shm-read* (ipc-posix-name \"apple.shm.notification_center\"))\n");
    if !list.is_empty() {
        sb.push_str(&format!(
            "(allow file-read-data{})\n",
            filters(list, "literal")
        ));
    }
    if !read.is_empty() {
        sb.push_str(&format!(
            "(allow file-read* file-map-executable process-exec{})\n",
            filters(read, "subpath")
        ));
    }
    if !write.is_empty() {
        sb.push_str(&format!(
            "(allow file-read* file-write* file-map-executable process-exec{})\n",
            filters(write, "subpath")
        ));
    }
    if net {
        sb.push_str("(allow network*)\n(allow system-socket)\n(allow mach-lookup");
        for s in NET_MACH_SERVICES {
            sb.push_str(&format!(" (global-name {})", quote(s)));
        }
        sb.push_str(")\n");
    }
    sb
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(p: &Path) -> Option<PathBuf> {
        // "/var" -> "/private/var"; everything under /var/x exists.
        let s = p.to_str()?;
        if s == "/" {
            Some("/".into())
        } else if s == "/var" || s.starts_with("/var/x") {
            Some(PathBuf::from("/private").join(s.trim_start_matches('/')))
        } else {
            None
        }
    }

    #[test]
    fn quoting_escapes_quotes_and_backslashes() {
        assert_eq!(quote(r#"a"b\c"#), r#""a\"b\\c""#);
        assert_eq!(quote("x\ny"), "\"x\\ny\"");
    }

    #[test]
    fn paths_get_their_real_spelling_too() {
        let s = spellings(Path::new("/var/x/new/deeper"), &fake);
        assert_eq!(
            s,
            vec![
                PathBuf::from("/var/x/new/deeper"),
                PathBuf::from("/private/var/x/new/deeper")
            ]
        );
        assert_eq!(
            spellings(Path::new("/usr"), &fake),
            vec![PathBuf::from("/usr")]
        );
    }

    #[test]
    fn profile_denies_by_default_and_lists_rules() {
        let p = profile(
            &["/dev".into()],
            &["/usr".into()],
            &["/var/x/work".into()],
            false,
            &fake,
        );
        assert!(p.starts_with("(version 1)\n(deny default)\n"));
        assert!(p.contains("(allow file-read-data (literal \"/dev\"))"));
        assert!(p.contains("process-exec (subpath \"/usr\"))"));
        assert!(p.contains("file-write* file-map-executable process-exec (subpath \"/var/x/work\") (subpath \"/private/var/x/work\"))"));
        assert!(!p.contains("network"));
        let open = profile(&[], &[], &[], true, &fake);
        assert!(open.contains("(allow network*)"));
        // Balanced parentheses (outside string literals).
        for text in [p, open] {
            let mut depth = 0i32;
            let mut in_str = false;
            let mut esc = false;
            for c in text.chars() {
                match (in_str, esc, c) {
                    (true, true, _) => esc = false,
                    (true, false, '\\') => esc = true,
                    (true, false, '"') => in_str = false,
                    (false, _, '"') => in_str = true,
                    (false, _, '(') => depth += 1,
                    (false, _, ')') => depth -= 1,
                    _ => {}
                }
                assert!(depth >= 0);
            }
            assert_eq!(depth, 0);
        }
    }
}
