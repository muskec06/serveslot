//! Fuzz entry points (faz-5/04). Each takes arbitrary bytes, as an
//! attacker or a broken disk would hand them over, and must return without
//! panicking, hanging or allocating far beyond the input.
//!
//! Used by the cargo-fuzz targets in `fuzz/` (nightly, libFuzzer) and by
//! the short random-input tests below, which run on stable in every
//! `cargo test`.

use std::path::Path;

use serveslot_proto::msg::Msg;

use crate::sign::{self, Signer, Trust};
use crate::{manifest, package};

/// The key every signature target trusts.
const SEED: [u8; 32] = [7; 32];

/// slot.toml text: parse, then validate what parsed.
pub fn manifest(data: &[u8]) {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let file = Path::new("slot.toml");
    if let Ok(m) = manifest::parse(file, text) {
        let _ = manifest::validate(file, &m);
    }
}

/// A `.slot` package (ustar members, SHA256SUMS, SIGNATURE).
pub fn package(data: &[u8]) {
    if let Ok(p) = package::inspect_reader(data) {
        let trust = Trust::Keys(vec![Signer::from_seed(SEED).public()]);
        let _ = sign::verify(&p.sums, p.signature.as_deref(), &trust);
        let _ = package::describe(&p);
    }
}

/// Signature and key texts. The first byte picks where the input splits
/// into (checksums, signature).
pub fn signature(data: &[u8]) {
    let Some((&cut, rest)) = data.split_first() else {
        return;
    };
    let cut = (cut as usize * rest.len()) / 256;
    let (a, b) = rest.split_at(cut);
    let sums = String::from_utf8_lossy(a);
    let sig = String::from_utf8_lossy(b);
    let trust = Trust::Keys(vec![Signer::from_seed(SEED).public()]);
    let _ = sign::check_lines(&sums, &sig);
    let _ = sign::verify(&sums, Some(&sig), &trust);
    let _ = sign::verify_release(&sums, &sig, &trust);
    let _ = sign::verify_index(&sums, &sig, &trust);
    let _ = sign::parse_public(&sig);
}

/// One control protocol frame; whatever decodes must encode back to a
/// frame that decodes to the same message.
pub fn message(data: &[u8]) {
    if let Ok(m) = Msg::decode(data) {
        let again = Msg::decode(&m.encode());
        assert_eq!(again.as_ref(), Ok(&m), "re-encoded frame differs");
    }
}

/// The fuzz targets by name, for the seed writer and the tests.
/// A fuzz target: name and entry point.
pub type Target = (&'static str, fn(&[u8]));

pub const TARGETS: [Target; 4] = [
    ("manifest", manifest),
    ("package", package),
    ("signature", signature),
    ("message", message),
];

/// Valid inputs for every target (starting points for mutation).
/// `work` is an empty folder for building a package.
pub fn seeds(work: &Path) -> Vec<(&'static str, Vec<u8>)> {
    use serveslot_proto::msg::{ErrorCode, Flow, Kind};
    let manifest_text = "name = \"meter\"\nversion = \"0.1.0\"\nexec = \"run.sh\"\n\
        args = [\"--fast\"]\n\n[limits]\nmemory_mb = 16\ncpu_percent = 20\n\n\
        [needs]\nnet = \"local\"\nread = [\"/etc/hosts\"]\nconnect = [\"127.0.0.1:80\"]\n\
        serial = [{ path = \"/dev/ttyUSB0\", baud = 9600 }]\n\
        i2c = [{ bus = 1, addresses = [0x48] }]\n\
        gpio = [{ chip = \"gpiochip0\", lines = [17], direction = \"output\" }]\n\n\
        [health]\nstable_seconds = 5\n\n\
        [[publish]]\ntopic = \"meter/raw\"\nrecord_size = 64\ncapacity = 16\nlossless = true\n\n\
        [[subscribe]]\ntopic = \"clock/tick\"\nrecord_size = 8\n";
    let mut out = vec![("manifest", manifest_text.as_bytes().to_vec())];

    let dir = work.join("plugin");
    std::fs::create_dir_all(dir.join("lib")).expect("seed folder");
    std::fs::write(dir.join("slot.toml"), manifest_text).expect("seed manifest");
    std::fs::write(dir.join("run.sh"), "#!/bin/sh\nexec sleep 1\n").expect("seed exec");
    std::fs::write(dir.join("lib/table.csv"), "a,b\n1,2\n").expect("seed data");
    let signer = Signer::from_seed(SEED);
    for (name, s) in [("unsigned.slot", None), ("signed.slot", Some(&signer))] {
        let file = work.join(name);
        package::pack(&dir, &[], &file, s).expect("seed package");
        out.push(("package", std::fs::read(&file).expect("seed package")));
    }

    let sums = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  a.deb\n";
    for sig in [
        signer.sign(sums),
        signer.sign_release(sums),
        signer.sign_index(sums),
    ] {
        let mut v = vec![(sums.len() * 256 / (sums.len() + sig.len())) as u8 + 1];
        v.extend_from_slice(sums.as_bytes());
        v.extend_from_slice(sig.as_bytes());
        out.push(("signature", v));
    }

    for m in [
        Msg::Hello { version: 4 },
        Msg::Welcome {
            version: 4,
            name: "meter".into(),
            devices: 1,
        },
        Msg::Open {
            kind: Kind::Subscribe,
            topic: "clock/tick".into(),
        },
        Msg::Granted {
            kind: Kind::Publish,
            topic: "meter/raw".into(),
            record_size: 64,
            capacity: 16,
            ring_len: 4096,
            signal_len: 4096,
            flow: Some(Flow {
                lossless: true,
                cursor: 2,
            }),
        },
        Msg::Connect {
            addr: "127.0.0.1:80".into(),
        },
        Msg::Error {
            code: ErrorCode::NotPermitted,
            message: "no".into(),
        },
    ] {
        out.push(("message", m.encode()));
    }
    out
}

/// xorshift64*: a small deterministic generator for the stable tests.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n.max(1) as u64) as usize
    }
}

/// Applies 1–4 random edits to `data`: flip a bit, set a byte to an
/// interesting value, insert, delete, truncate, or duplicate a chunk.
pub fn mutate(rng: &mut Rng, data: &mut Vec<u8>) {
    const INTERESTING: [u8; 10] = [0, 1, 0x7f, 0x80, 0xff, b'"', b'\n', b'=', b'[', b'7'];
    for _ in 0..1 + rng.below(4) {
        let len = data.len();
        match rng.below(6) {
            0 if len > 0 => {
                let i = rng.below(len);
                data[i] ^= 1 << rng.below(8);
            }
            1 if len > 0 => {
                let i = rng.below(len);
                data[i] = INTERESTING[rng.below(INTERESTING.len())];
            }
            2 => {
                let i = rng.below(len + 1);
                data.insert(i, rng.next_u64() as u8);
            }
            3 if len > 0 => {
                let i = rng.below(len);
                let n = 1 + rng.below((len - i).min(16));
                data.drain(i..i + n);
            }
            4 => data.truncate(rng.below(len + 1)),
            _ if len > 0 => {
                let i = rng.below(len);
                let n = 1 + rng.below((len - i).min(64));
                let chunk = data[i..i + n].to_vec();
                let at = rng.below(len + 1);
                data.splice(at..at, chunk);
            }
            _ => data.push(rng.next_u64() as u8),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mutations per target and seed in every `cargo test`.
    const ROUNDS: usize = 1500;

    fn work(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("serveslot-fuzz-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn seeds_are_accepted() {
        let w = work("seeds");
        let seeds = seeds(&w);
        let p = seeds.iter().find(|(t, _)| *t == "package").unwrap();
        assert!(package::inspect_reader(&p.1[..]).is_ok());
        let m = seeds.iter().find(|(t, _)| *t == "manifest").unwrap();
        let text = std::str::from_utf8(&m.1).unwrap();
        let parsed = manifest::parse(Path::new("slot.toml"), text).unwrap();
        // The seed's paths (/etc/hosts, /dev/ttyUSB0) are Unix paths: on
        // Windows they are not absolute, so validation rightly flags them.
        let errors = manifest::validate(Path::new("slot.toml"), &parsed);
        assert!(!cfg!(unix) || errors.is_empty(), "{errors:?}");
        for (t, s) in seeds.iter().filter(|(t, _)| *t == "message") {
            assert!(Msg::decode(s).is_ok(), "{t}");
        }
        let _ = std::fs::remove_dir_all(&w);
    }

    #[test]
    fn random_inputs_are_refused_cleanly() {
        let w = work("random");
        let seeds = seeds(&w);
        let mut rng = Rng::new(0x5e57_5107);
        for (name, f) in TARGETS {
            // Pure noise first, then mutations of each valid seed.
            for _ in 0..ROUNDS / 5 {
                let n = rng.below(600);
                let noise: Vec<u8> = (0..n).map(|_| rng.next_u64() as u8).collect();
                f(&noise);
            }
            for (_, seed) in seeds.iter().filter(|(t, _)| *t == name) {
                for _ in 0..ROUNDS {
                    let mut d = seed.clone();
                    mutate(&mut rng, &mut d);
                    f(&d);
                }
            }
        }
        let _ = std::fs::remove_dir_all(&w);
    }

    /// A header that claims a 64 MiB member on a tiny input is refused
    /// without allocating 64 MiB (regression, faz-5/04).
    #[test]
    fn short_package_with_large_size_is_refused() {
        let w = work("large");
        let seeds = seeds(&w);
        let mut p = seeds
            .iter()
            .find(|(t, _)| *t == "package")
            .unwrap()
            .1
            .clone();
        p.truncate(1024);
        // Member size field of the first header: 0o377777777 = 64 MiB - 1.
        p[124..136].copy_from_slice(b"00377777777\0");
        p[148..156].copy_from_slice(b"        ");
        let sum: u32 = p[..512].iter().map(|&b| u32::from(b)).sum();
        p[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        /// Records the largest buffer the parser asks to fill: the old
        /// code allocated the claimed size and asked for all of it.
        struct Probe<'a>(&'a [u8], usize);
        impl std::io::Read for Probe<'_> {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.1 = self.1.max(buf.len());
                self.0.read(buf)
            }
        }
        let mut r = Probe(&p, 0);
        let e = package::inspect_reader(&mut r).unwrap_err();
        assert!(e.contains("truncated"), "{e}");
        assert!(r.1 < 1 << 20, "asked for {} bytes at once", r.1);
        let _ = std::fs::remove_dir_all(&w);
    }

    /// Writes the seeds as fuzz corpus files:
    /// `FUZZ_SEEDS_DIR=fuzz/corpus cargo test -p serveslot-core write_fuzz_seeds -- --ignored`
    #[test]
    #[ignore]
    fn write_fuzz_seeds() {
        let dir =
            std::path::PathBuf::from(std::env::var("FUZZ_SEEDS_DIR").expect("FUZZ_SEEDS_DIR"));
        let w = work("write");
        for (i, (t, s)) in seeds(&w).into_iter().enumerate() {
            std::fs::create_dir_all(dir.join(t)).unwrap();
            std::fs::write(dir.join(t).join(format!("seed-{i}")), s).unwrap();
        }
        let _ = std::fs::remove_dir_all(&w);
    }
}
