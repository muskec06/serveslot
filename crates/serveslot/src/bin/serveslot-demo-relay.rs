//! Demo plugin for the embedded example: reads frames from one topic,
//! applies a gain (body bytes `min(255, b * 3 / 2)`, 16-byte header kept)
//! and publishes them on another. Exits with code 3 after `crash_after`
//! frames (0 = never) to show crash isolation.
//!
//! `serveslot-demo-relay <in-topic> <out-topic> <crash_after>`
//!
//! `serveslot-demo-relay --stdio` applies the same gain to records framed as
//! u32 length (little-endian) + bytes on stdin/stdout, for the socket
//! comparison of the desktop demo (scripts/desktop_bench.py).

use std::io::{Read, Write};

fn gain(frame: &[u8], out: &mut [u8]) {
    if frame.len() < 16 {
        out.copy_from_slice(frame);
        return;
    }
    out[..16].copy_from_slice(&frame[..16]);
    for (o, &i) in out[16..].iter_mut().zip(&frame[16..]) {
        *o = (u16::from(i) * 3 / 2).min(255) as u8;
    }
}

fn stdio() -> std::io::Result<()> {
    let (mut src, mut dst) = (std::io::stdin().lock(), std::io::stdout().lock());
    let (mut buf, mut out) = (Vec::new(), Vec::new());
    let mut head = [0u8; 4];
    while src.read_exact(&mut head).is_ok() {
        let n = u32::from_le_bytes(head) as usize;
        buf.resize(n, 0);
        out.resize(n, 0);
        src.read_exact(&mut buf)?;
        if n >= 16 {
            gain(&buf, &mut out);
        }
        dst.write_all(&head)?;
        dst.write_all(&out)?;
        dst.flush()?;
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a == ["--stdio"] {
        return stdio();
    }
    let (Some(input), Some(output)) = (a.first(), a.get(1)) else {
        eprintln!("usage: serveslot-demo-relay <in-topic> <out-topic> <crash_after>");
        std::process::exit(2);
    };
    let crash_after: u64 = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);
    let client = serveslot_sdk::Client::from_env()?;
    let mut sub = client.subscriber(input)?;
    let mut publ = client.publisher(output)?;
    println!("relay ready, crash after {crash_after}");
    let mut n = 0u64;
    loop {
        // The result goes straight into the output ring. The input frame is
        // read where it lies on a lossless topic; on a lossy one `recv_with`
        // first copies it out and checks it, so a slow relay (a sanitizer
        // build) still forwards whole frames instead of dropping torn ones
        // (faz-9/05, 07).
        sub.recv_with(|frame| -> std::io::Result<()> {
            let mut out = publ.loan(frame.len())?;
            gain(frame, &mut out);
            out.commit();
            Ok(())
        })?;
        n += 1;
        if crash_after > 0 && n == crash_after {
            println!("relay: deliberate crash after {n} frames");
            std::process::exit(3);
        }
    }
}
