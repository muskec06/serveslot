//! Package signatures (Ed25519, D-052).
//!
//! A signature covers a package's SHA256SUMS text, prefixed with a domain
//! string so it can never be confused with a signature over anything else.
//! It is stored as the package member `SIGNATURE`, one line per signer:
//! `ed25519 <public key hex> <signature hex>`.
//!
//! Key files are text: `serveslot-secret-key-v1 <seed hex>` (mode 600) and
//! `serveslot-public-key-v1 <public key hex> [comment]`. Trusted public keys
//! are the `*.pub` files of a folder (default /etc/serveslot/trusted).
//!
//! A trusted key file may scope the key (faz-8/06f P4, D-099) with a line
//! `allow <pattern>...`: a pattern is a plugin name or a prefix ending in
//! `*` (`acme-*`; `*` alone is every plugin). The runtime's own package
//! (`serveslotd`) is matched only by the exact name `serveslotd`, never by
//! a wildcard, and so is the release SHA256SUMS signature: a plugin
//! vendor's key cannot replace the runtime. Without an `allow` line a key
//! may sign any plugin but not the runtime. Lines starting with `#` are
//! comments.
//!
//! The same keys sign package repository indexes (the `serveslot` tool),
//! under their own domain string, so an index signature is never a valid
//! package signature and the other way round. A third domain signs the
//! SHA256SUMS file of a release download (`serveslotd sign-sums`), so a
//! release signature is neither of the other two.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use ed25519_compact::{KeyPair, PublicKey, Seed, Signature};

pub const SIGNATURE: &str = "SIGNATURE";
#[cfg(unix)]
pub const DEFAULT_TRUST_DIR: &str = "/etc/serveslot/trusted";
#[cfg(windows)]
pub const DEFAULT_TRUST_DIR: &str = r"C:\ProgramData\Serveslot\trusted";
const DOMAIN: &[u8] = b"serveslot .slot v1\n";
const INDEX_DOMAIN: &[u8] = b"serveslot index v1\n";
const RELEASE_DOMAIN: &[u8] = b"serveslot release sums v1\n";
const SECRET_TAG: &str = "serveslot-secret-key-v1";
const PUBLIC_TAG: &str = "serveslot-public-key-v1";

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// Short id of a public key for messages: its first 16 hex digits.
pub fn key_id(pk: &PublicKey) -> String {
    hex(&pk[..8])
}

fn message(sums: &str) -> Vec<u8> {
    message_in(DOMAIN, sums)
}

fn message_in(domain: &[u8], text: &str) -> Vec<u8> {
    let mut m = domain.to_vec();
    m.extend_from_slice(text.as_bytes());
    m
}

/// A secret key loaded from its file.
pub struct Signer {
    kp: KeyPair,
}

impl Signer {
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let seed = text
            .trim()
            .strip_prefix(SECRET_TAG)
            .map(str::trim)
            .and_then(unhex)
            .filter(|s| s.len() == Seed::BYTES)
            .ok_or(format!("{}: not an serveslot secret key", path.display()))?;
        let seed = Seed::from_slice(&seed).map_err(|e| e.to_string())?;
        Ok(Self {
            kp: KeyPair::from_seed(seed),
        })
    }

    /// A key from a fixed seed (tests and fuzzing; real keys come from
    /// [`keygen`]).
    pub fn from_seed(seed: [u8; Seed::BYTES]) -> Self {
        Self {
            kp: KeyPair::from_seed(Seed::new(seed)),
        }
    }

    pub fn public(&self) -> PublicKey {
        self.kp.pk
    }

    /// The SIGNATURE line for a package with this SHA256SUMS text.
    pub fn sign(&self, sums: &str) -> String {
        let sig = self.kp.sk.sign(message(sums), None);
        format!("ed25519 {} {}\n", hex(&self.kp.pk[..]), hex(&sig[..]))
    }

    /// The signature line for a release's SHA256SUMS file.
    pub fn sign_release(&self, sums: &str) -> String {
        let sig = self.kp.sk.sign(message_in(RELEASE_DOMAIN, sums), None);
        format!("ed25519 {} {}\n", hex(&self.kp.pk[..]), hex(&sig[..]))
    }

    /// The signature line for a repository index with this text.
    pub fn sign_index(&self, text: &str) -> String {
        let sig = self.kp.sk.sign(message_in(INDEX_DOMAIN, text), None);
        format!("ed25519 {} {}\n", hex(&self.kp.pk[..]), hex(&sig[..]))
    }
}

/// Writes `<base>.key` (mode 600, never overwritten) and `<base>.pub`.
pub fn keygen(base: &Path, comment: &str) -> Result<(PathBuf, PathBuf), String> {
    keygen_allowing(base, comment, &[])
}

/// [`keygen`] with an `allow` line in the public key file (none if empty).
pub fn keygen_allowing(
    base: &Path,
    comment: &str,
    allow: &[String],
) -> Result<(PathBuf, PathBuf), String> {
    for p in allow {
        check_pattern(p)?;
    }
    let mut seed = [0u8; Seed::BYTES];
    crate::osutil::random(&mut seed).map_err(|e| format!("random seed: {e}"))?;
    let kp = KeyPair::from_seed(Seed::new(seed));
    let key = base.with_extension("key");
    let public = base.with_extension("pub");
    let mut f =
        crate::osutil::create_new(&key, 0o600).map_err(|e| format!("{}: {e}", key.display()))?;
    f.write_all(format!("{SECRET_TAG} {}\n", hex(&seed)).as_bytes())
        .and_then(|()| f.sync_all())
        .map_err(|e| e.to_string())?;
    let comment = comment.replace('\n', " ");
    crate::osutil::write_replace(
        &public,
        format!(
            "{PUBLIC_TAG} {} {comment}\n{}",
            hex(&kp.pk[..]),
            if allow.is_empty() {
                String::new()
            } else {
                format!("allow {}\n", allow.join(" "))
            }
        )
        .as_bytes(),
        0o644,
    )
    .map_err(|e| format!("{}: {e}", public.display()))?;
    Ok((key, public))
}

/// Parses one public key file.
pub fn load_public(path: &Path) -> Result<PublicKey, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    parse_public(&text).ok_or(format!("{}: not an serveslot public key", path.display()))
}

/// Parses the text of a public key file.
pub fn parse_public(text: &str) -> Option<PublicKey> {
    let mut parts = text.split_whitespace();
    let ok = parts.next() == Some(PUBLIC_TAG);
    parts
        .next()
        .filter(|_| ok)
        .and_then(unhex)
        .and_then(|b| PublicKey::from_slice(&b).ok())
}

/// The name of the runtime's own package; only an exact `allow` entry
/// matches it.
pub const RUNTIME: &str = "serveslotd";

/// A pattern of an `allow` line: a name, a prefix ending in `*`, or `*`.
fn check_pattern(p: &str) -> Result<(), String> {
    let stem = p.strip_suffix('*').unwrap_or(p);
    let ok = (!stem.is_empty() || p == "*")
        && stem
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "bad allow pattern {p:?} (a name, a prefix ending in *, or *)"
        ))
    }
}

/// A key from a trust folder with what it may sign.
#[derive(Debug, Clone, PartialEq)]
pub struct Scoped {
    pub key: PublicKey,
    /// Patterns of the `allow` line; `None` without one (every plugin,
    /// not the runtime).
    pub allow: Option<Vec<String>>,
}

impl Scoped {
    /// Whether this key may sign the package named `name`.
    pub fn allows(&self, name: &str) -> bool {
        let Some(pats) = &self.allow else {
            return name != RUNTIME;
        };
        pats.iter().any(|p| {
            p == name
                || (name != RUNTIME
                    && p.strip_suffix('*')
                        .is_some_and(|stem| name.starts_with(stem)))
        })
    }
}

/// Parses a trusted key file: the key line, then optional `allow` and
/// comment lines; anything else is an error.
pub fn parse_trusted(text: &str) -> Result<Scoped, String> {
    let mut lines = text.lines().filter(|l| {
        let t = l.trim();
        !t.is_empty() && !t.starts_with('#')
    });
    let key = lines
        .next()
        .and_then(parse_public)
        .ok_or("not an serveslot public key")?;
    let mut allow: Option<Vec<String>> = None;
    for l in lines {
        let mut w = l.split_whitespace();
        if w.next() != Some("allow") {
            return Err(format!("unknown line {l:?} (only `allow <pattern>...`)"));
        }
        let pats: Vec<String> = w.map(str::to_string).collect();
        if pats.is_empty() {
            return Err("empty allow line".into());
        }
        for p in &pats {
            check_pattern(p)?;
        }
        allow.get_or_insert_with(Vec::new).extend(pats);
    }
    Ok(Scoped { key, allow })
}

/// Which signatures an unpack accepts.
pub enum Trust {
    /// A valid signature by one of these keys is required; each may sign
    /// anything (keys given by a program, e.g. an embedding host).
    Keys(Vec<PublicKey>),
    /// Keys of a trust folder, each limited by its `allow` line.
    Scoped(Vec<Scoped>),
    /// Signatures are not checked (explicit opt-out, e.g. development).
    AllowUnsigned,
}

impl Trust {
    /// Every `*.pub` in `dir`; a malformed key file is an error, not skipped.
    pub fn from_dir(dir: &Path) -> Result<Self, String> {
        let mut keys = Vec::new();
        let entries =
            fs::read_dir(dir).map_err(|e| format!("trusted keys {}: {e}", dir.display()))?;
        for e in entries {
            let p = e.map_err(|e| e.to_string())?.path();
            if p.extension().is_some_and(|x| x == "pub") {
                let text = fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                keys.push(parse_trusted(&text).map_err(|e| format!("{}: {e}", p.display()))?);
            }
        }
        if keys.is_empty() {
            return Err(format!("no trusted keys (*.pub) in {}", dir.display()));
        }
        Ok(Trust::Scoped(keys))
    }

    /// Whether `key` may sign the package named `name` (`None`: unsigned
    /// is allowed, nothing to check).
    fn allows(&self, key: &PublicKey, name: &str) -> Option<bool> {
        match self {
            Trust::AllowUnsigned => None,
            Trust::Keys(k) => Some(k.contains(key)),
            Trust::Scoped(k) => Some(k.iter().any(|s| s.key == *key && s.allows(name))),
        }
    }

    /// Whether `key` is in this trust at all, whatever its scope.
    fn knows(&self, key: &PublicKey) -> bool {
        match self {
            Trust::AllowUnsigned => false,
            Trust::Keys(k) => k.contains(key),
            Trust::Scoped(k) => k.iter().any(|s| s.key == *key),
        }
    }
}

/// One parsed SIGNATURE line.
pub struct Line {
    pub key: PublicKey,
    pub valid: bool,
}

/// Parses SIGNATURE text and checks every line against `sums`.
pub fn check_lines(sums: &str, text: &str) -> Result<Vec<Line>, String> {
    check_lines_in(&message(sums), text)
}

fn check_lines_in(msg: &[u8], text: &str) -> Result<Vec<Line>, String> {
    let mut out = Vec::new();
    for l in text.lines() {
        let f: Vec<&str> = l.split(' ').collect();
        let [alg, pk, sig] = f[..] else {
            return Err(format!("bad {SIGNATURE} line: {l:?}"));
        };
        if alg != "ed25519" {
            return Err(format!("{SIGNATURE}: unknown algorithm {alg:?}"));
        }
        let key = unhex(pk)
            .and_then(|b| PublicKey::from_slice(&b).ok())
            .ok_or(format!("{SIGNATURE}: bad public key"))?;
        let sig = unhex(sig)
            .and_then(|b| Signature::from_slice(&b).ok())
            .ok_or(format!("{SIGNATURE}: bad signature encoding"))?;
        out.push(Line {
            valid: key.verify(msg, &sig).is_ok(),
            key,
        });
    }
    if out.is_empty() {
        return Err(format!("{SIGNATURE} is empty"));
    }
    Ok(out)
}

/// Verifies the signature of the package named `name` against `trust`;
/// returns who signed it (key id), or a note that nothing was checked. A
/// trusted key whose `allow` line does not cover `name` does not count.
pub fn verify(
    sums: &str,
    signature: Option<&str>,
    trust: &Trust,
    name: &str,
) -> Result<String, String> {
    if matches!(trust, Trust::AllowUnsigned) {
        return Ok("not checked (unsigned allowed)".into());
    }
    let text = signature.ok_or("package is not signed")?;
    let lines = check_lines(sums, text)?;
    lines
        .iter()
        .find(|l| l.valid && trust.allows(&l.key, name) == Some(true))
        .map(|l| key_id(&l.key))
        .ok_or_else(|| {
            let seen: Vec<String> = lines
                .iter()
                .map(|l| {
                    let note = if !l.valid {
                        " (invalid)"
                    } else if trust.knows(&l.key) {
                        " (trusted, but not for this name)"
                    } else {
                        ""
                    };
                    format!("{}{note}", key_id(&l.key))
                })
                .collect();
            format!(
                "no valid signature by a key trusted for {name:?} (signed by: {})",
                seen.join(", ")
            )
        })
}

/// Verifies a repository index signature (`index.sig`) against `trust`;
/// returns the signer's key id. Unsigned indexes are refused even with
/// [`Trust::AllowUnsigned`]: the index is what makes plain HTTP safe.
pub fn verify_index(text: &str, signature: &str, trust: &Trust) -> Result<String, String> {
    if matches!(trust, Trust::AllowUnsigned) {
        return Err("a repository index needs trusted keys".into());
    }
    let lines = check_lines_in(&message_in(INDEX_DOMAIN, text), signature)?;
    lines
        .iter()
        .find(|l| l.valid && trust.knows(&l.key))
        .map(|l| key_id(&l.key))
        .ok_or_else(|| "index signature is not valid for any trusted key".into())
}

/// Verifies a release SHA256SUMS signature (`SHA256SUMS*.sig`) against
/// `trust`; returns the signer's key id. Unsigned is never accepted. The
/// key must be trusted for the runtime ([`RUNTIME`]): a release is the
/// runtime's own files.
pub fn verify_release(sums: &str, signature: &str, trust: &Trust) -> Result<String, String> {
    if matches!(trust, Trust::AllowUnsigned) {
        return Err("release checksums need trusted keys".into());
    }
    let lines = check_lines_in(&message_in(RELEASE_DOMAIN, sums), signature)?;
    lines
        .iter()
        .find(|l| l.valid && trust.allows(&l.key, RUNTIME) == Some(true))
        .map(|l| key_id(&l.key))
        .ok_or_else(|| {
            format!("checksum signature is not valid for any key trusted for {RUNTIME:?} (`allow {RUNTIME}`)")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("serveslot-sign-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn sign_and_verify() {
        let d = tmp("sv");
        let (key, public) = keygen(&d.join("dev"), "dev key").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&key).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert!(keygen(&d.join("dev"), "again").is_err(), "overwrote a key");
        let s = Signer::load(&key).unwrap();
        assert_eq!(load_public(&public).unwrap(), s.public());
        let sums = "abc  slot.toml\n";
        let sig = s.sign(sums);
        let trust = Trust::from_dir(&d).unwrap();
        assert_eq!(
            verify(sums, Some(&sig), &trust, "p").unwrap(),
            key_id(&s.public())
        );
        // Other content, unsigned, untrusted signer, garbage.
        assert!(verify("abd  slot.toml\n", Some(&sig), &trust, "p").is_err());
        assert!(verify(sums, None, &trust, "p").is_err());
        fs::create_dir_all(d.join("other")).unwrap();
        let (k2, _) = keygen(&d.join("other").join("x"), "").unwrap();
        let other = Signer::load(&k2).unwrap().sign(sums);
        let e = verify(sums, Some(&other), &trust, "p").unwrap_err();
        assert!(e.contains("trusted"), "{e}");
        // Two signers: one trusted is enough.
        assert!(verify(sums, Some(&format!("{other}{sig}")), &trust, "p").is_ok());
        assert!(verify(sums, Some("ed25519 zz zz\n"), &trust, "p").is_err());
        assert!(verify(sums, Some(""), &trust, "p").is_err());
        assert!(verify(sums, None, &Trust::AllowUnsigned, "p").is_ok());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn bad_key_files() {
        let d = tmp("bad");
        fs::write(d.join("a.pub"), "serveslot-public-key-v1 1234\n").unwrap();
        assert!(Trust::from_dir(&d).is_err());
        fs::write(d.join("a.pub"), "ssh-ed25519 AAAA\n").unwrap();
        assert!(Trust::from_dir(&d).is_err());
        fs::remove_file(d.join("a.pub")).unwrap();
        assert!(Trust::from_dir(&d).is_err(), "empty trust dir accepted");
        fs::write(d.join("x.key"), "serveslot-secret-key-v1 00\n").unwrap();
        assert!(Signer::load(&d.join("x.key")).is_err());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn index_and_package_signatures_are_not_interchangeable() {
        let dir = std::env::temp_dir().join(format!("es-sign-idx-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (key, public) = keygen(&dir.join("k"), "t").unwrap();
        let signer = Signer::load(&key).unwrap();
        let trust = Trust::Keys(vec![load_public(&public).unwrap()]);
        let text = "serveslot-index 1\nserial 1\n";
        let isig = signer.sign_index(text);
        assert!(verify_index(text, &isig, &trust).is_ok());
        assert!(verify_index("serveslot-index 1\nserial 2\n", &isig, &trust).is_err());
        // A package signature over the same text is not an index signature,
        // and an index signature is not a package signature.
        assert!(verify_index(text, &signer.sign(text), &trust).is_err());
        assert!(verify(text, Some(&isig), &trust, "p").is_err());
        assert!(verify_index(text, &isig, &Trust::AllowUnsigned).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn release_signatures_have_their_own_domain() {
        let dir = std::env::temp_dir().join(format!("es-sign-rel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (key, public) = keygen(&dir.join("k"), "t").unwrap();
        let signer = Signer::load(&key).unwrap();
        let trust = Trust::Keys(vec![load_public(&public).unwrap()]);
        let sums = "00  serveslot_0.1.0_amd64.deb\n";
        let rsig = signer.sign_release(sums);
        assert!(verify_release(sums, &rsig, &trust).is_ok());
        assert!(verify_release("01  serveslot_0.1.0_amd64.deb\n", &rsig, &trust).is_err());
        assert!(verify_release(sums, &signer.sign(sums), &trust).is_err());
        assert!(verify_release(sums, &signer.sign_index(sums), &trust).is_err());
        assert!(verify(sums, Some(&rsig), &trust, "p").is_err());
        assert!(verify_index(sums, &rsig, &trust).is_err());
        assert!(verify_release(sums, &rsig, &Trust::AllowUnsigned).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    /// faz-8/06f P4: a key's `allow` line limits which packages it signs;
    /// the runtime needs an exact `serveslotd` entry.
    #[test]
    fn trusted_keys_are_scoped() {
        let d = tmp("scope");
        let vendor = keygen_allowing(&d.join("vendor"), "acme", &["acme-*".into()]).unwrap();
        let plain = keygen(&d.join("plain"), "").unwrap();
        let rel = keygen_allowing(&d.join("rel"), "", &["serveslotd".into(), "*".into()]).unwrap();
        let trust = Trust::from_dir(&d).unwrap();
        let sums = "abc  slot.toml\n";
        let sig = |k: &PathBuf| Signer::load(k).unwrap().sign(sums);
        let ok = |k: &PathBuf, name: &str| verify(sums, Some(&sig(k)), &trust, name).is_ok();
        assert!(ok(&vendor.0, "acme-cam"));
        assert!(!ok(&vendor.0, "other"));
        assert!(!ok(&vendor.0, RUNTIME));
        assert!(ok(&plain.0, "other"));
        assert!(!ok(&plain.0, RUNTIME), "an unscoped key signed the runtime");
        assert!(ok(&rel.0, RUNTIME) && ok(&rel.0, "other"));
        let e = verify(sums, Some(&sig(&vendor.0)), &trust, "other").unwrap_err();
        assert!(e.contains("not for this name"), "{e}");
        // Release sums need the runtime scope too.
        let rs = |k: &PathBuf| Signer::load(k).unwrap().sign_release(sums);
        assert!(verify_release(sums, &rs(&rel.0), &trust).is_ok());
        assert!(verify_release(sums, &rs(&plain.0), &trust).is_err());
        // `*` and prefixes never match the runtime.
        let star = Scoped {
            key: Signer::load(&plain.0).unwrap().public(),
            allow: Some(vec!["*".into(), "serveslot*".into()]),
        };
        assert!(star.allows("x") && !star.allows(RUNTIME));
        // Malformed scope lines are errors, not ignored.
        let pk = fs::read_to_string(&plain.1).unwrap();
        for bad in [
            "allow\n",
            "allow ../x\n",
            "allow A*\n",
            "deny x\n",
            "allow **\n",
        ] {
            assert!(parse_trusted(&format!("{pk}{bad}")).is_err(), "{bad:?}");
        }
        let c = parse_trusted(&format!("# note\n{pk}allow a b-*\n\n# end\n")).unwrap();
        assert_eq!(c.allow, Some(vec!["a".into(), "b-*".into()]));
        assert!(keygen_allowing(&d.join("bad"), "", &["a/b".into()]).is_err());
        let _ = fs::remove_dir_all(&d);
    }
}
