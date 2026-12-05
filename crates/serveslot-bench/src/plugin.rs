//! The media pipeline's stages as Serveslot plugins (faz-1/07b): the same
//! work as `pipeline.rs` (fill, gain filter, histogram summary), but each
//! stage is a plugin under `serveslotd` and the links are manifest topics
//! (`lossless = true`: the producer waits, the consumer reads in place).
//! `scripts/media_serveslotd.py` writes the manifests and measures.
//!
//! - `plugin-src <topic> <size> <interval_ns>`: sends frames forever;
//! - `plugin-filter <in> <out> <size>`: gain 1.5 from slot to slot;
//! - `plugin-sink <topic> <size> <skip> <n> <result.json>`: ignores the
//!   first `skip` frames (start-up), summarises the next `n`, writes the
//!   result, then keeps draining.

use std::time::Duration;

use serveslot_sdk::Client;

use crate::{filter_fn, paths, sys};

fn num<T: std::str::FromStr>(s: &str, what: &str) -> Result<T, String> {
    s.parse().map_err(|_| format!("bad {what}: {s}"))
}

fn client() -> Result<Client, String> {
    Client::from_env().map_err(|e| format!("not under serveslotd: {e}"))
}

pub fn src(args: &[String]) -> Result<(), String> {
    let [topic, size, interval] = args else {
        return Err("plugin-src <topic> <size> <interval_ns>".into());
    };
    let (size, interval): (usize, u64) = (num(size, "size")?, num(interval, "interval")?);
    let mut out = client()?.publisher(topic).map_err(|e| e.to_string())?;
    let start = sys::now_ns();
    for seq in 0u64.. {
        if interval > 0 {
            let target = start + seq * interval;
            let now = sys::now_ns();
            if target > now {
                std::thread::sleep(Duration::from_nanos(target - now));
            }
        }
        out.send_with(size, |b| paths::fill(b, seq))
            .map_err(|e| format!("send {seq}: {e}"))?;
    }
    Ok(())
}

pub fn filter(args: &[String]) -> Result<(), String> {
    let [input, output, size] = args else {
        return Err("plugin-filter <in> <out> <size>".into());
    };
    let size: usize = num(size, "size")?;
    let c = client()?;
    let mut input = c.subscriber(input).map_err(|e| e.to_string())?;
    let mut out = c.publisher(output).map_err(|e| e.to_string())?;
    loop {
        input
            .recv_with(|frame| {
                out.send_with(size, |o| {
                    filter_fn::filter(&frame[16..], &mut o[16..]);
                    o[..16].copy_from_slice(&frame[..16]);
                })
            })
            .map_err(|e| format!("filter send: {e}"))?;
    }
}

fn gain(b: u8) -> u8 {
    (u16::from(b) * 3 / 2).min(255) as u8
}

pub fn sink(args: &[String]) -> Result<(), String> {
    let [topic, _size, skip, n, result] = args else {
        return Err("plugin-sink <topic> <size> <skip> <n> <result.json>".into());
    };
    let (skip, n): (u64, usize) = (num(skip, "skip")?, num(n, "n")?);
    let mut input = client()?.subscriber(topic).map_err(|e| e.to_string())?;
    let mut hist = [0u64; 256];
    let mut summarise = |frame: &[u8]| {
        for &b in &frame[16..] {
            hist[b as usize] += 1;
        }
        let seq = u64::from_le_bytes(frame[..8].try_into().unwrap());
        let stamp = u64::from_le_bytes(frame[8..16].try_into().unwrap());
        let g = gain(seq as u8);
        let ok = frame[16..].iter().step_by(4093).all(|&b| b == g) && frame.last() == Some(&g);
        (seq, stamp, ok)
    };
    for _ in 0..skip {
        input.recv_with(&mut summarise);
    }
    let (mut lat, mut gaps, mut bad) = (Vec::with_capacity(n), 0u64, 0u64);
    let (mut prev, mut first, mut last) = (None::<u64>, 0u64, 0u64);
    while lat.len() < n {
        let (seq, stamp, ok) = input.recv_with(&mut summarise);
        let done = sys::now_ns();
        gaps += u64::from(prev.is_some_and(|p| p + 1 != seq));
        bad += u64::from(!ok);
        prev = Some(seq);
        if lat.is_empty() {
            first = done;
        }
        last = done;
        lat.push(done.saturating_sub(stamp));
    }
    lat.sort_unstable();
    let p = |q: f64| crate::percentile(&lat, q) as f64 / 1e3;
    let json = format!(
        "{{\"frames\": {n}, \"secs\": {:.6}, \"p50_us\": {:.1}, \"p99_us\": {:.1}, \"max_us\": {:.1}, \"gaps\": {gaps}, \"bad\": {bad}, \"lost\": {}, \"in_place\": {}, \"hist255\": {}}}\n",
        (last - first) as f64 / 1e9,
        p(0.5),
        p(0.99),
        *lat.last().unwrap() as f64 / 1e3,
        input.lost(),
        input.is_lossless(),
        hist[255]
    );
    let tmp = format!("{result}.tmp");
    std::fs::write(&tmp, json).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, result).map_err(|e| e.to_string())?;
    loop {
        input.recv_with(|_| ());
    }
}
