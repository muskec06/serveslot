//! Embedded soak (faz-6/03b): an application embeds a `Host`, publishes on
//! two topics and reads the answers of two relay plugins. One relay crashes
//! by itself every `CRASH_AFTER` records; every 15 s the application kills
//! a plugin; every 60 s it installs a signed package, sends a record through
//! it and removes it. `scripts/embedded_soak.py` samples this process from
//! outside (RSS, fds, threads, plugin processes); this program prints one
//! JSON line with what it saw when it ends.
//!
//! `serveslot-demo-soak <work-dir> <seconds>`
//! The relay binary (`serveslot-demo-relay`) is expected next to this one.

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("serveslot-demo-soak: Linux only");
    std::process::exit(2);
}

#[cfg(target_os = "linux")]
fn main() -> std::io::Result<()> {
    soak::main()
}

#[cfg(target_os = "linux")]
mod soak {
    use std::io;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    use serveslot::{Config, Event, Host, RunAs, State, Trust};
    use serveslot_core::sign::Signer;

    /// Records per second on each application topic.
    const RATE: u64 = 1000;
    /// The `b` relay exits after this many records (about every 30 s).
    const CRASH_AFTER: u64 = 30_000;
    const KILL_EVERY: Duration = Duration::from_secs(15);
    const PACKAGE_EVERY: Duration = Duration::from_secs(60);

    /// `var` in milliseconds if set (for leak hunting), else `default`;
    /// 0 turns the action off.
    fn every(var: &str, default: Duration) -> Option<Duration> {
        match std::env::var(var).ok().and_then(|v| v.parse::<u64>().ok()) {
            Some(0) => None,
            Some(ms) => Some(Duration::from_millis(ms)),
            None => Some(default),
        }
    }

    fn slot(slots: &Path, name: &str, relay: &Path, crash_after: u64) -> io::Result<()> {
        std::fs::create_dir_all(slots.join(name))?;
        std::fs::write(
            slots.join(name).join("slot.toml"),
            format!(
                "name = \"{name}\"\nversion = \"1\"\nexec = {relay:?}\n\
                 args = [\"app/{name}\", \"{name}/out\", \"{crash_after}\"]\n\n\
                 [[subscribe]]\ntopic = \"app/{name}\"\nrecord_size = 64\n\n\
                 [[publish]]\ntopic = \"{name}/out\"\nrecord_size = 64\n"
            ),
        )
    }

    fn package(dir: &Path, relay: &Path, signer: &Signer) -> io::Result<PathBuf> {
        let src = dir.join("pkg-extra");
        std::fs::create_dir_all(&src)?;
        std::fs::write(
            src.join("slot.toml"),
            "name = \"extra\"\nversion = \"1\"\nexec = \"serveslot-demo-relay\"\n\
             args = [\"extra/in\", \"extra/out\", \"0\"]\n\n\
             [[subscribe]]\ntopic = \"extra/in\"\nrecord_size = 64\n\n\
             [[publish]]\ntopic = \"extra/out\"\nrecord_size = 64\n",
        )?;
        let out = dir.join("extra.slot");
        serveslot_core::package::pack(&src, &[relay.to_path_buf()], &out, Some(signer))
            .map_err(io::Error::other)?;
        Ok(out)
    }

    fn pid_of(host: &Host, name: &str) -> Option<u32> {
        host.status()
            .iter()
            .find(|s| s.name == name)
            .and_then(|s| match s.state {
                State::Running { pid } => Some(pid),
                _ => None,
            })
    }

    /// Installs the package, sends records through it until one comes back
    /// (10 s at most), removes it.
    /// The application's publisher on `extra/in` is kept across cycles: a
    /// host hands out one publisher per topic.
    fn package_cycle(
        host: &Host,
        pkg: &Path,
        trust: &Trust,
        publ: &mut Option<serveslot::Publisher>,
    ) -> Result<(), String> {
        host.install(pkg, trust)
            .map_err(|e| format!("install: {e}"))?;
        let through = (|| {
            if publ.is_none() {
                let mut p = host
                    .publisher("extra/in")
                    .map_err(|e| format!("publisher: {e}"))?;
                p.set_send_timeout(Some(Duration::from_millis(50)));
                *publ = Some(p);
            }
            let p = publ.as_mut().unwrap();
            let mut s = host
                .subscriber("extra/out")
                .map_err(|e| format!("subscriber: {e}"))?;
            let mut buf = [0u8; 64];
            let end = Instant::now() + Duration::from_secs(10);
            while Instant::now() < end {
                let _ = p.send(&[9u8; 64]);
                if s.recv_timeout(&mut buf, Duration::from_millis(20))
                    .is_some_and(|n| n > 0)
                {
                    return Ok(());
                }
            }
            Err("no record came back through extra".to_string())
        })();
        host.remove("extra").map_err(|e| format!("remove: {e}"))?;
        through
    }

    struct Stream {
        name: &'static str,
        publ: serveslot::Publisher,
        sub: serveslot::Subscriber,
        sent: u64,
        send_errors: u64,
        received: u64,
        last: Instant,
        longest_gap: Duration,
    }

    pub fn main() -> io::Result<()> {
        let a: Vec<String> = std::env::args().skip(1).collect();
        let (Some(dir), Some(secs)) = (a.first(), a.get(1).and_then(|s| s.parse::<u64>().ok()))
        else {
            eprintln!("usage: serveslot-demo-soak <work-dir> <seconds>");
            std::process::exit(2);
        };
        let dir = PathBuf::from(dir);
        let relay = std::env::current_exe()?.with_file_name("serveslot-demo-relay");
        let slots = dir.join("slots");
        slot(&slots, "a", &relay, 0)?;
        slot(&slots, "b", &relay, CRASH_AFTER)?;
        let signer = Signer::from_seed([7; 32]);
        let trust = Trust::Keys(vec![signer.public()]);
        let pkg = package(&dir, &relay, &signer)?;

        let cfg = Config {
            state_dir: dir.join("state"),
            run_as: RunAs::Same,
            cgroup: false,
            ..Config::default()
        };
        let host = Host::builder(&slots).config(cfg).start()?;
        if !host.wait_for(Duration::from_secs(10), |_| {
            pid_of(&host, "a").is_some() && pid_of(&host, "b").is_some()
        }) {
            return Err(io::Error::other(format!(
                "relays did not start: {:?}",
                host.status()
            )));
        }
        let start = Instant::now();
        let mut streams = Vec::new();
        for name in ["a", "b"] {
            let mut publ = host.publisher(&format!("app/{name}"))?;
            publ.set_send_timeout(Some(Duration::from_millis(20)));
            streams.push(Stream {
                name,
                publ,
                sub: host.subscriber(&format!("{name}/out"))?,
                sent: 0,
                send_errors: 0,
                received: 0,
                last: start,
                longest_gap: Duration::ZERO,
            });
        }
        println!("{{\"ready\": true, \"pid\": {}}}", std::process::id());

        let (mut kills, mut kill_misses, mut exits, mut failed) = (0u64, 0u64, 0u64, Vec::new());
        let (mut cycles, mut cycle_errors, mut extra_publ) = (0u64, Vec::new(), None);
        let kill_every = every("SERVESLOT_SOAK_KILL_MS", KILL_EVERY);
        let pkg_every = every("SERVESLOT_SOAK_PACKAGE_MS", PACKAGE_EVERY);
        let far = Duration::from_secs(secs + 3600);
        let mut next_kill = start + kill_every.unwrap_or(far);
        let mut next_pkg = start + pkg_every.map_or(far, |d| d / 2);
        let end = start + Duration::from_secs(secs);
        let mut buf = [0u8; 64];
        let mut tick = 0u64;
        while Instant::now() < end {
            let now = Instant::now();
            for s in &mut streams {
                // Paced to RATE records per second per stream.
                let due = now.duration_since(start).as_millis() as u64 * RATE / 1000;
                while s.sent < due {
                    s.sent += 1;
                    if s.publ.send(&[1u8; 64]).is_err() {
                        s.send_errors += 1;
                        break;
                    }
                }
                while s.sub.try_recv(&mut buf).is_some() {
                    s.received += 1;
                    s.longest_gap = s.longest_gap.max(now.duration_since(s.last));
                    s.last = now;
                }
            }
            while let Ok(e) = host.events().try_recv() {
                match e {
                    Event::Exited { .. } => exits += 1,
                    Event::Failed { name, reason } => failed.push(format!("{name}: {reason}")),
                    _ => {}
                }
            }
            if now >= next_kill {
                next_kill += kill_every.unwrap_or(far);
                let name = streams[(tick % 2) as usize].name;
                tick += 1;
                // The `b` relay also exits by itself every 30 000 records,
                // in step with these kills: a kill that finds it exiting
                // tries once more after the restart. Only a second miss
                // (stale status) counts.
                let mut hit = false;
                for attempt in 0..2 {
                    if attempt > 0 {
                        std::thread::sleep(Duration::from_millis(500));
                    }
                    if let Some(pid) = pid_of(&host, name) {
                        hit = Command::new("kill")
                            .args(["-KILL", &pid.to_string()])
                            .stderr(std::process::Stdio::null())
                            .status()?
                            .success();
                    }
                    if hit {
                        break;
                    }
                }
                if hit {
                    kills += 1
                } else {
                    kill_misses += 1
                }
            }
            if now >= next_pkg {
                next_pkg += pkg_every.unwrap_or(far);
                cycles += 1;
                if let Err(e) = package_cycle(&host, &pkg, &trust, &mut extra_publ) {
                    cycle_errors.push(e);
                }
            }
            std::thread::sleep(Duration::from_millis(1));
        }

        let fresh: Vec<String> = streams
            .iter()
            .map(|s| {
                format!(
                    "\"{}\": {{\"sent\": {}, \"send_errors\": {}, \"received\": {}, \"last_s_ago\": {:.2}, \"longest_gap_s\": {:.2}}}",
                    s.name,
                    s.sent,
                    s.send_errors,
                    s.received,
                    s.last.elapsed().as_secs_f64(),
                    s.longest_gap.as_secs_f64()
                )
            })
            .collect();
        drop((streams, extra_publ));
        let t = Instant::now();
        host.stop();
        let stop_s = t.elapsed().as_secs_f64();
        let quote = |v: &[String]| {
            v.iter()
                .map(|s| format!("{s:?}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        println!(
            "{{\"seconds\": {secs}, \"streams\": {{{}}}, \"kills\": {kills}, \"kill_misses\": {kill_misses}, \
             \"exits\": {exits}, \"failed\": [{}], \"package_cycles\": {cycles}, \"package_errors\": [{}], \
             \"stop_s\": {stop_s:.3}}}",
            fresh.join(", "),
            quote(&failed),
            quote(&cycle_errors)
        );
        Ok(())
    }
}
