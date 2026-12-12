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
        format!("{PUBLIC_TAG} {} {comment}\n", hex(&kp.pk[..])).as_bytes(),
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

/// Which signatures an unpack accepts.
pub enum Trust {
    /// A valid signature by one of these keys is required.
    Keys(Vec<PublicKey>),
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
                keys.push(load_public(&p)?);
            }
        }
        if keys.is_empty() {
            return Err(format!("no trusted keys (*.pub) in {}", dir.display()));
        }
        Ok(Trust::Keys(keys))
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

/// Verifies a package's signature against `trust`; returns who signed it
/// (key id), or a note that nothing was checked.
pub fn verify(sums: &str, signature: Option<&str>, trust: &Trust) -> Result<String, String> {
    let keys = match trust {
        Trust::AllowUnsigned => return Ok("not checked (unsigned allowed)".into()),
        Trust::Keys(k) => k,
    };
    let text = signature.ok_or("package is not signed")?;
    let lines = check_lines(sums, text)?;
    lines
        .iter()
        .find(|l| l.valid && keys.contains(&l.key))
        .map(|l| key_id(&l.key))
        .ok_or_else(|| {
            let seen: Vec<String> = lines
                .iter()
                .map(|l| {
                    format!(
                        "{}{}",
                        key_id(&l.key),
                        if l.valid { "" } else { " (invalid)" }
                    )
                })
                .collect();
            format!(
                "no valid signature by a trusted key (signed by: {})",
                seen.join(", ")
            )
        })
}

/// Verifies a repository index signature (`index.sig`) against `trust`;
/// returns the signer's key id. Unsigned indexes are refused even with
/// [`Trust::AllowUnsigned`]: the index is what makes plain HTTP safe.
pub fn verify_index(text: &str, signature: &str, trust: &Trust) -> Result<String, String> {
    let Trust::Keys(keys) = trust else {
        return Err("a repository index needs trusted keys".into());
    };
    let lines = check_lines_in(&message_in(INDEX_DOMAIN, text), signature)?;
    lines
        .iter()
        .find(|l| l.valid && keys.contains(&l.key))
        .map(|l| key_id(&l.key))
        .ok_or_else(|| "index signature is not valid for any trusted key".into())
}

/// Verifies a release SHA256SUMS signature (`SHA256SUMS*.sig`) against
/// `trust`; returns the signer's key id. Unsigned is never accepted.
pub fn verify_release(sums: &str, signature: &str, trust: &Trust) -> Result<String, String> {
    let Trust::Keys(keys) = trust else {
        return Err("release checksums need trusted keys".into());
    };
    let lines = check_lines_in(&message_in(RELEASE_DOMAIN, sums), signature)?;
    lines
        .iter()
        .find(|l| l.valid && keys.contains(&l.key))
        .map(|l| key_id(&l.key))
        .ok_or_else(|| "checksum signature is not valid for any trusted key".into())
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
            verify(sums, Some(&sig), &trust).unwrap(),
            key_id(&s.public())
        );
        // Other content, unsigned, untrusted signer, garbage.
        assert!(verify("abd  slot.toml\n", Some(&sig), &trust).is_err());
        assert!(verify(sums, None, &trust).is_err());
        fs::create_dir_all(d.join("other")).unwrap();
        let (k2, _) = keygen(&d.join("other").join("x"), "").unwrap();
        let other = Signer::load(&k2).unwrap().sign(sums);
        let e = verify(sums, Some(&other), &trust).unwrap_err();
        assert!(e.contains("trusted"), "{e}");
        // Two signers: one trusted is enough.
        assert!(verify(sums, Some(&format!("{other}{sig}")), &trust).is_ok());
        assert!(verify(sums, Some("ed25519 zz zz\n"), &trust).is_err());
        assert!(verify(sums, Some(""), &trust).is_err());
        assert!(verify(sums, None, &Trust::AllowUnsigned).is_ok());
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
        assert!(verify(text, Some(&isig), &trust).is_err());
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
        assert!(verify(sums, Some(&rsig), &trust).is_err());
        assert!(verify_index(sums, &rsig, &trust).is_err());
        assert!(verify_release(sums, &rsig, &Trust::AllowUnsigned).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
