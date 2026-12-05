//! Demo plugin for the embedded example: reads frames from one topic,
//! applies a gain (body bytes `min(255, b * 3 / 2)`, 16-byte header kept)
//! and publishes them on another. Exits with code 3 after `crash_after`
//! frames (0 = never) to show crash isolation.
//!
//! `serveslot-demo-relay <in-topic> <out-topic> <crash_after>`

fn main() -> std::io::Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (Some(input), Some(output)) = (a.first(), a.get(1)) else {
        eprintln!("usage: serveslot-demo-relay <in-topic> <out-topic> <crash_after>");
        std::process::exit(2);
    };
    let crash_after: u64 = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);
    let client = serveslot_sdk::Client::from_env()?;
    let mut sub = client.subscriber(input)?;
    let mut publ = client.publisher(output)?;
    let mut buf = vec![0u8; sub.record_size()];
    println!("relay ready, crash after {crash_after}");
    let mut n = 0u64;
    loop {
        let len = sub.recv(&mut buf);
        let frame = &buf[..len];
        publ.send_with(len, |out| {
            out[..16].copy_from_slice(&frame[..16]);
            for (o, &i) in out[16..].iter_mut().zip(&frame[16..]) {
                *o = (u16::from(i) * 3 / 2).min(255) as u8;
            }
        })?;
        n += 1;
        if crash_after > 0 && n == crash_after {
            println!("relay: deliberate crash after {n} frames");
            std::process::exit(3);
        }
    }
}
