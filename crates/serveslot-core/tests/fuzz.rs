//! Fuzz-style test: manifest parsing and validation must reject any text
//! with a diagnostic, never panic.

use std::path::Path;

use serveslot_core::manifest::{self, Loaded};

/// Small deterministic PRNG (xorshift64*), so a failure reproduces.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn bytes(&mut self, max: usize) -> Vec<u8> {
        let n = self.below(max + 1);
        (0..n).map(|_| self.next() as u8).collect()
    }

    /// Flips, replaces, inserts, removes or truncates a few bytes.
    fn mutate(&mut self, mut v: Vec<u8>) -> Vec<u8> {
        for _ in 0..1 + self.below(4) {
            let i = self.below(v.len());
            match self.below(6) {
                0 if !v.is_empty() => v[i] ^= 1 << self.below(8),
                1 if !v.is_empty() => v[i] = self.next() as u8,
                2 if !v.is_empty() => v[i] = [0, 0x7f, 0x80, 0xff][self.below(4)],
                3 => v.insert(i, self.next() as u8),
                4 if !v.is_empty() => {
                    v.remove(i);
                }
                _ => v.truncate(i),
            }
        }
        v
    }
}

/// Iterations per fuzz test; `SERVESLOT_FUZZ_ITERS` raises it for long runs.
fn iters(default: usize) -> usize {
    std::env::var("SERVESLOT_FUZZ_ITERS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

#[test]
fn fuzz_manifest_parser() {
    // Seed manifests covering every section.
    let samples: Vec<Vec<u8>> = [
        "name = \"src\"\nversion = \"1\"\nexec = \"src\"\nargs = [\"a\", \"b\"]\n\n[[publish]]\ntopic = \"frames/raw\"\nrecord_size = 6220800\ncapacity = 8\nlossless = true\n",
        "name = \"filter\"\nversion = \"2.1\"\nexec = \"filter\"\n\n[limits]\nmemory_mb = 64\ncpu_percent = 50\n\n[needs]\nread = [\"/etc/x\"]\nwrite = [\"/var/lib/f\"]\nnet = \"none\"\nconnect = [\"127.0.0.1:1883\"]\n\n[[subscribe]]\ntopic = \"a\"\nrecord_size = 64\n\n[[publish]]\ntopic = \"b\"\nrecord_size = 4096\n",
        "name = \"sink\"\nversion = \"1\"\nexec = \"sink\"\n\n[health]\nstable_seconds = 30\n\n[[subscribe]]\ntopic = \"b\"\nrecord_size = 4096\n",
    ]
    .iter()
    .map(|t| t.as_bytes().to_vec())
    .collect();
    assert!(samples.len() >= 3);
    let mut r = Rng(0x5eed_0008);
    let file = Path::new("fuzz/slot.toml");
    for _ in 0..iters(20_000) {
        let i = r.below(samples.len());
        let bytes = if r.below(8) == 0 {
            r.bytes(200)
        } else {
            r.mutate(samples[i].clone())
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        if let Ok(m) = manifest::parse(file, &text) {
            let loaded = vec![Loaded {
                manifest: m,
                file: file.into(),
            }];
            let _ = manifest::validate_set(&loaded);
        }
    }
}
