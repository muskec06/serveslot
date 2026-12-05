//! Records above the old 64 KiB limit through serveslotd manifests
//! (faz-1/02, Edgeslot E-1): 4 MiB records with a 4-slot ring; a lossless
//! topic at full speed loses nothing (faz-1/03, Edgeslot E-2).

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use edgeslotd::supervisor::RunAs;
use serveslotd::Config;

const STAGE: &str = env!("CARGO_BIN_EXE_serveslot-stage");

/// Runs src -> sink under serveslotd and returns the sink's JSON result.
fn run(tag: &str, size: usize, interval_us: u32, n: usize, lossless: bool) -> String {
    let d = std::env::temp_dir().join(format!("serveslot-large-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let slots = d.join("slots");
    let result = d.join("result.json");
    let size = size.to_string();
    let flow = if lossless { "lossless = true\n" } else { "" };
    let write = |name: &str, text: String| {
        fs::create_dir_all(slots.join(name)).unwrap();
        fs::write(slots.join(name).join("slot.toml"), text).unwrap();
    };
    write(
        "src",
        format!(
            "name = \"src\"\nversion = \"1\"\nexec = {STAGE:?}\nargs = [\"src\", \"{size}\", \"{interval_us}\", \"--topic\", \"big\"]\n\n\
             [[publish]]\ntopic = \"big\"\nrecord_size = {size}\ncapacity = 4\n{flow}"
        ),
    );
    write(
        "sink",
        format!(
            "name = \"sink\"\nversion = \"1\"\nexec = {STAGE:?}\nargs = [\"sink\", \"{size}\", \"{n}\", {:?}, \"--topic\", \"big\"]\n\n\
             [needs]\nwrite = [{:?}]\n\n[[subscribe]]\ntopic = \"big\"\nrecord_size = {size}\n",
            result.display().to_string(),
            d.display().to_string()
        ),
    );
    assert!(
        serveslotd::check(&slots).is_empty(),
        "{:?}",
        serveslotd::check(&slots)
    );
    let cfg = Config {
        state_dir: d.join("state"),
        cgroup: false,
        run_as: RunAs::Same,
        ..serveslotd::server_config(None)
    };
    let (mut sup, _) = serveslotd::start(&slots, cfg).expect("start");
    let end = Instant::now() + Duration::from_secs(60);
    while !result.exists() {
        sup.tick();
        assert!(Instant::now() < end, "no result; {:?}", sup.status());
        std::thread::sleep(Duration::from_millis(10));
    }
    sup.shutdown();
    let r = fs::read_to_string(&result).unwrap();
    let _ = fs::remove_dir_all(Path::new(&d));
    r
}

#[test]
fn four_mib_records_flow_under_serveslotd() {
    let r = run("lossy", 4 << 20, 5000, 40, false);
    assert!(
        r.contains("\"records\": 40") && r.contains("\"bad\": 0"),
        "{r}"
    );
}

#[test]
fn lossless_topic_at_full_speed_loses_nothing() {
    // No pacing: the source runs as fast as the ring lets it, so a lossy
    // ring would drop records; the sink reads each one in place.
    let r = run("lossless", 1 << 20, 0, 300, true);
    assert!(
        r.contains("\"records\": 300") && r.contains("\"lost\": 0,") && r.contains("\"bad\": 0"),
        "{r}"
    );
}
