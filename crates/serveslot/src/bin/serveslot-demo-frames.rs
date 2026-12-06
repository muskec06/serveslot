//! Embedded-mode demo application (faz-0/05): streams frames through a
//! plugin chain running in separate processes, while the plugin crashes on
//! purpose; the application keeps running and counts lost frames.
//!
//! `serveslot-demo-frames [--frames 6000] [--fps 1000] [--size 65536]
//!                       [--crash-after 1500] [--out result.json]`
//!
//! app --app/frames--> relay (gain, crashes every N frames) --fx/out--> app
//! The relay binary (`serveslot-demo-relay`) is expected next to this one.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serveslot::{Config, Event, Host, RunAs};

fn now_ns() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos() as u64
}

fn arg(args: &[String], name: &str, default: u64) -> u64 {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn body_byte(seq: u64, i: usize) -> u8 {
    (seq as usize).wrapping_add(i * 31) as u8
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let frames = arg(&args, "--frames", 6000);
    let fps = arg(&args, "--fps", 1000).max(1);
    let size = arg(&args, "--size", 65536) as usize;
    let crash_after = arg(&args, "--crash-after", 1500);
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .cloned();

    let exe = std::env::current_exe()?;
    let relay = exe.with_file_name(format!(
        "serveslot-demo-relay{}",
        std::env::consts::EXE_SUFFIX
    ));
    let dir = std::env::temp_dir().join(format!("serveslot-frames-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("slots/relay"))?;
    std::fs::write(
        dir.join("slots/relay/slot.toml"),
        format!(
            "name = \"relay\"\nversion = \"1\"\nexec = {:?}\nargs = [\"app/frames\", \"fx/out\", \"{crash_after}\"]\n\n\
             [[subscribe]]\ntopic = \"app/frames\"\nrecord_size = {size}\n\n\
             [[publish]]\ntopic = \"fx/out\"\nrecord_size = {size}\n",
            relay.display().to_string()
        ),
    )?;
    let cfg = Config {
        state_dir: dir.join("state"),
        run_as: RunAs::Same,
        backoff_initial: Duration::from_millis(20),
        backoff_max: Duration::from_millis(200),
        max_failures: 1000,
        // A plugin that ran this long counts as healthy: each crash restarts
        // after the initial backoff instead of a growing one.
        stable_after: Duration::from_millis(500),
        cgroup: false,
        ..Config::default()
    };
    let host = Host::builder(dir.join("slots")).config(cfg).start()?;
    let mut publ = host.publisher("app/frames")?;
    let mut sub = host.subscriber("fx/out")?;
    let running = |st: &[serveslot::Status]| {
        st.iter()
            .all(|s| matches!(s.state, serveslot::State::Running { .. }))
    };
    if !host.wait_for(Duration::from_secs(10), running) {
        return Err(std::io::Error::other("relay did not start"));
    }
    // The relay subscribes right after start; give it a moment.
    std::thread::sleep(Duration::from_millis(200));

    // Receiver: the application's own thread, reading the plugin's output.
    let done = Arc::new(AtomicBool::new(false));
    let rx = {
        let done = Arc::clone(&done);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; size];
            let mut seen = BTreeSet::new();
            let mut bad = 0u64;
            let mut lat = Vec::new();
            while !done.load(Ordering::Relaxed) {
                let Some(n) = sub.recv_timeout(&mut buf, Duration::from_millis(50)) else {
                    continue;
                };
                let t = now_ns();
                let seq = u64::from_le_bytes(buf[..8].try_into().unwrap());
                let stamp = u64::from_le_bytes(buf[8..16].try_into().unwrap());
                let i = 16 + (seq as usize * 7) % (n - 16);
                let want = (u16::from(body_byte(seq, i)) * 3 / 2).min(255) as u8;
                if buf[i] != want {
                    bad += 1;
                }
                lat.push(t.saturating_sub(stamp) / 1000);
                seen.insert(seq);
            }
            (seen, bad, lat, sub.lost())
        })
    };

    let mut crashes = Vec::new(); // (exit time, back time)
    let mut down_since: Option<Instant> = None;
    let mut events = Vec::new();
    let mut buf = vec![0u8; size];
    let interval = Duration::from_nanos(1_000_000_000 / fps);
    let start = Instant::now();
    for seq in 0..frames {
        let target = start + interval * seq as u32;
        if let Some(d) = target.checked_duration_since(Instant::now()) {
            std::thread::sleep(d);
        }
        for (i, b) in buf.iter_mut().enumerate().skip(16) {
            *b = body_byte(seq, i);
        }
        buf[..8].copy_from_slice(&seq.to_le_bytes());
        buf[8..16].copy_from_slice(&now_ns().to_le_bytes());
        publ.send(&buf)?;
        while let Ok(ev) = host.events().try_recv() {
            match &ev {
                Event::Exited { .. } => down_since = Some(Instant::now()),
                Event::Started { restarts, .. } if *restarts > 0 => {
                    // A crash and restart can fall between two polls.
                    let down = down_since.take().map(|t| t.elapsed());
                    crashes.push(down.map(|d| d.as_secs_f64() * 1000.0));
                }
                _ => {}
            }
            events.push(format!("{ev:?}"));
        }
    }
    let send_secs = start.elapsed().as_secs_f64();
    std::thread::sleep(Duration::from_millis(300));
    done.store(true, Ordering::Relaxed);
    let (seen, bad, mut lat, sub_lost) = rx.join().expect("receiver thread");
    let restarts = host
        .status()
        .first()
        .map(|s| s.restarts)
        .unwrap_or_default();
    host.stop();
    let _ = std::fs::remove_dir_all(&dir);

    let received = seen.len() as u64;
    let lost = frames - received;
    // Gaps: runs of missing sequence numbers.
    let mut gaps = Vec::new();
    let mut prev: Option<u64> = None;
    for &s in &seen {
        if let Some(p) = prev {
            if s > p + 1 {
                gaps.push(s - p - 1);
            }
        }
        prev = Some(s);
    }
    lat.sort_unstable();
    let pct = |q: f64| {
        if lat.is_empty() {
            0
        } else {
            lat[((lat.len() - 1) as f64 * q).round() as usize]
        }
    };
    let downs: Vec<f64> = crashes.iter().flatten().copied().collect();
    let json = format!(
        "{{\"bench\": \"embedded\", \"frames\": {frames}, \"fps\": {fps}, \"size\": {size}, \"crash_after\": {crash_after}, \
         \"send_secs\": {send_secs:.3}, \"received\": {received}, \"lost\": {lost}, \"bad_output\": {bad}, \
         \"restarts\": {restarts}, \"gaps\": {}, \"lost_per_restart\": {:.1}, \"downtime_ms\": {downs:?}, \
         \"latency_us\": {{\"p50\": {}, \"p99\": {}, \"max\": {}}}, \"subscriber_lost\": {sub_lost}, \"app_alive\": true}}",
        gaps.len(),
        lost as f64 / f64::from(restarts.max(1)),
        pct(0.5),
        pct(0.99),
        lat.last().copied().unwrap_or(0),
    );
    println!("{json}");
    if let Some(f) = out {
        std::fs::write(f, format!("{json}\n"))?;
    }
    Ok(())
}
