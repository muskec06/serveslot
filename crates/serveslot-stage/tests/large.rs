//! Records above the old 64 KiB limit through serveslotd manifests
//! (faz-1/02, Edgeslot E-1): 4 MiB records with a 4-slot ring.

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use edgeslotd::supervisor::RunAs;
use serveslotd::Config;

const STAGE: &str = env!("CARGO_BIN_EXE_serveslot-stage");

#[test]
fn four_mib_records_flow_under_serveslotd() {
    let d = std::env::temp_dir().join(format!("serveslot-large-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let slots = d.join("slots");
    let result = d.join("result.json");
    let size = (4 << 20).to_string();
    let write = |name: &str, text: String| {
        fs::create_dir_all(slots.join(name)).unwrap();
        fs::write(slots.join(name).join("slot.toml"), text).unwrap();
    };
    write(
        "src",
        format!(
            "name = \"src\"\nversion = \"1\"\nexec = {STAGE:?}\nargs = [\"src\", \"{size}\", \"5000\", \"--topic\", \"big\"]\n\n\
             [[publish]]\ntopic = \"big\"\nrecord_size = {size}\ncapacity = 4\n"
        ),
    );
    write(
        "sink",
        format!(
            "name = \"sink\"\nversion = \"1\"\nexec = {STAGE:?}\nargs = [\"sink\", \"{size}\", \"40\", {:?}, \"--topic\", \"big\"]\n\n\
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
    let end = Instant::now() + Duration::from_secs(30);
    while !result.exists() {
        sup.tick();
        assert!(Instant::now() < end, "no result; {:?}", sup.status());
        std::thread::sleep(Duration::from_millis(10));
    }
    sup.shutdown();
    let r = fs::read_to_string(&result).unwrap();
    assert!(
        r.contains("\"records\": 40") && r.contains("\"bad\": 0"),
        "{r}"
    );
    let _ = fs::remove_dir_all(Path::new(&d));
}
