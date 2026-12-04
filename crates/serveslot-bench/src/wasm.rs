//! WASM comparison (faz-0/03b): the same filter (`filter_fn.rs`) run
//! natively, in wasmtime and through Extism, per record size.
//!
//! In-process variants are timed per call on one thread (wall time, median
//! of `reps` runs of `n` calls). The Serveslot variant is a native plugin in
//! its own process fed through shared memory (one-way pipeline stage), timed
//! with the IPC harness.

use std::fmt::Write as _;
use std::path::Path;
use std::time::Instant;

use crate::filter_fn::{filter, filter_in_place};

/// (variant, (ns median, min, max)).
pub type Row = (&'static str, (f64, f64, f64));

pub struct Guests {
    pub raw: Vec<u8>,
    pub extism: Vec<u8>,
}

impl Guests {
    pub fn load(dir: &Path) -> Result<Guests, String> {
        let read = |n: &str| {
            std::fs::read(dir.join(n)).map_err(|e| format!("{}: {e}", dir.join(n).display()))
        };
        Ok(Guests {
            raw: read("bench_guest_raw.wasm")?,
            extism: read("bench_guest_extism.wasm")?,
        })
    }
}

/// Same filter as a hand-written module: lets tests run without the wasm32
/// toolchain (not used for the published numbers).
pub const TEST_WAT: &str = r#"(module
  (memory (export "memory") 1 65536)
  (global $top (mut i32) (i32.const 1024))
  (func (export "alloc") (param $len i32) (result i32)
    (local $p i32)
    (local.set $p (global.get $top))
    (global.set $top (i32.add (local.get $p) (local.get $len)))
    (if (i32.gt_u (global.get $top) (i32.mul (memory.size) (i32.const 65536)))
      (then (drop (memory.grow (i32.add (i32.shr_u (local.get $len) (i32.const 16)) (i32.const 1))))))
    (local.get $p))
  (func (export "filter") (param $p i32) (param $len i32)
    (local $end i32) (local $v i32)
    (local.set $end (i32.add (local.get $p) (local.get $len)))
    (block $done (loop $l
      (br_if $done (i32.ge_u (local.get $p) (local.get $end)))
      (local.set $v (i32.shr_u (i32.mul (i32.load8_u (local.get $p)) (i32.const 3)) (i32.const 1)))
      (if (i32.gt_u (local.get $v) (i32.const 255)) (then (local.set $v (i32.const 255))))
      (i32.store8 (local.get $p) (local.get $v))
      (local.set $p (i32.add (local.get $p) (i32.const 1)))
      (br $l))))
)"#;

/// A wasmtime instance of the raw guest with one buffer of `size` bytes.
pub struct Raw {
    store: wasmtime::Store<()>,
    mem: wasmtime::Memory,
    call: wasmtime::TypedFunc<(u32, u32), ()>,
    ptr: u32,
    size: usize,
}

impl Raw {
    pub fn new(wasm: &[u8], size: usize) -> Result<Raw, String> {
        let e = |x: wasmtime::Error| x.to_string();
        let engine = wasmtime::Engine::default();
        let module = wasmtime::Module::new(&engine, wasm).map_err(e)?;
        let mut store = wasmtime::Store::new(&engine, ());
        let inst = wasmtime::Instance::new(&mut store, &module, &[]).map_err(e)?;
        let alloc = inst
            .get_typed_func::<u32, u32>(&mut store, "alloc")
            .map_err(e)?;
        let call = inst
            .get_typed_func::<(u32, u32), ()>(&mut store, "filter")
            .map_err(e)?;
        let mem = inst.get_memory(&mut store, "memory").ok_or("no memory")?;
        let ptr = alloc.call(&mut store, size as u32).map_err(e)?;
        Ok(Raw {
            store,
            mem,
            call,
            ptr,
            size,
        })
    }

    /// Copy in, filter, copy out.
    pub fn full(&mut self, input: &[u8], out: &mut [u8]) {
        let p = self.ptr as usize;
        self.mem.write(&mut self.store, p, input).unwrap();
        self.call
            .call(&mut self.store, (self.ptr, self.size as u32))
            .unwrap();
        self.mem.read(&self.store, p, out).unwrap();
    }

    /// Filter only (the record is already in linear memory).
    pub fn compute(&mut self) {
        self.call
            .call(&mut self.store, (self.ptr, self.size as u32))
            .unwrap();
    }

    /// The guest buffer, for checking.
    pub fn buffer(&self) -> &[u8] {
        let p = self.ptr as usize;
        &self.mem.data(&self.store)[p..p + self.size]
    }
}

pub struct Ext(extism::Plugin);

impl Ext {
    pub fn new(wasm: &[u8]) -> Result<Ext, String> {
        extism::Plugin::new(wasm, [], false)
            .map(Ext)
            .map_err(|e| e.to_string())
    }

    pub fn call(&mut self, input: &[u8], out: &mut [u8]) {
        let r: &[u8] = self.0.call("filter", input).unwrap();
        out.copy_from_slice(r);
    }
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() {
        0.0
    } else {
        v[v.len() / 2]
    }
}

/// Median ns per call over `reps` runs of `n` calls (one warm-up run first).
fn time(n: u64, reps: usize, mut f: impl FnMut()) -> (f64, f64, f64) {
    let mut per = Vec::new();
    for rep in 0..=reps {
        let t = Instant::now();
        for _ in 0..n {
            f();
        }
        if rep > 0 {
            per.push(t.elapsed().as_nanos() as f64 / n as f64);
        }
    }
    let lo = per.iter().cloned().fold(f64::MAX, f64::min);
    let hi = per.iter().cloned().fold(0.0, f64::max);
    (median(per), lo, hi)
}

fn input(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i * 7 + 3) as u8).collect()
}

fn expected(inp: &[u8]) -> Vec<u8> {
    let mut out = vec![0; inp.len()];
    filter(inp, &mut out);
    out
}

/// Runs the in-process variants for one size; returns (name, ns median, min, max).
pub fn in_process(
    g: &Guests,
    size: usize,
    n: u64,
    reps: usize,
    native_only: bool,
) -> Result<Vec<Row>, String> {
    let inp = input(size);
    let want = expected(&inp);
    let mut out = vec![0u8; size];
    let mut rows = Vec::new();

    rows.push((
        "native-inproc",
        time(n, reps, || filter(std::hint::black_box(&inp), &mut out)),
    ));
    let mut copy = inp.clone();
    rows.push((
        "native-inproc-inplace",
        time(n, reps, || filter_in_place(std::hint::black_box(&mut copy))),
    ));

    if native_only {
        // Built with `-C target-cpu=native` (scripts/bench_wasm.sh).
        for r in rows.iter_mut() {
            r.0 = match r.0 {
                "native-inproc" => "native-inproc-cpu-native",
                _ => "native-inproc-inplace-cpu-native",
            };
        }
        return Ok(rows);
    }
    let mut raw = Raw::new(&g.raw, size)?;
    out.fill(0);
    raw.full(&inp, &mut out);
    if out != want {
        return Err("wasmtime: wrong output".into());
    }
    rows.push(("wasmtime-full", time(n, reps, || raw.full(&inp, &mut out))));
    rows.push(("wasmtime-compute", time(n, reps, || raw.compute())));
    let _ = raw.buffer();

    if g.extism.is_empty() {
        return Ok(rows);
    }
    let mut ext = Ext::new(&g.extism)?;
    out.fill(0);
    ext.call(&inp, &mut out);
    if out != want {
        return Err("extism: wrong output".into());
    }
    rows.push(("extism-call", time(n, reps, || ext.call(&inp, &mut out))));
    Ok(rows)
}

/// Calls per run: ~256 MiB of data, 50..=20 000 calls.
pub fn calls(size: usize, quick: bool) -> u64 {
    let n = ((256u64 << 20) / size as u64).clamp(50, 20_000);
    if quick {
        (n / 16).max(10)
    } else {
        n
    }
}

pub fn row_json(size: usize, name: &str, ns: (f64, f64, f64), note: &str) -> String {
    let mut j = String::new();
    let _ = write!(
        j,
        "{{\"variant\": \"{name}\", \"size\": {size}, \"ns_per_record\": {:.0}, \"ns_min\": {:.0}, \"ns_max\": {:.0}, \
         \"mb_s\": {:.1}, \"note\": \"{note}\"}}",
        ns.0,
        ns.1,
        ns.2,
        size as f64 / ns.0 * 1e3
    );
    j
}
