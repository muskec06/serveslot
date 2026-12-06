//! The media pipeline's stages as plugins under serveslotd (faz-1/07b):
//! src -> filter -> sink over lossless manifest topics, small frames.

#![cfg(unix)]

use std::fs;
use std::time::{Duration, Instant};

use serveslot_core::supervisor::RunAs;
use serveslotd::Config;

const BENCH: &str = env!("CARGO_BIN_EXE_serveslot-bench");

#[test]
fn media_pipeline_runs_as_plugins() {
    let d = std::env::temp_dir().join(format!("serveslot-media-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let slots = d.join("slots");
    let result = d.join("r.json");
    let size = 256 * 1024;
    let publish = |t: &str| {
        format!(
            "[[publish]]\ntopic = \"{t}\"\nrecord_size = {size}\ncapacity = 4\nlossless = true\n"
        )
    };
    let subscribe = |t: &str| format!("[[subscribe]]\ntopic = \"{t}\"\nrecord_size = {size}\n");
    let write = |name: &str, args: &[String], topics: String| {
        fs::create_dir_all(slots.join(name)).unwrap();
        let args: Vec<String> = args.iter().map(|a| format!("{a:?}")).collect();
        fs::write(
            slots.join(name).join("slot.toml"),
            format!(
                "name = \"{name}\"\nversion = \"1\"\nexec = {BENCH:?}\nargs = [{}]\n\n{topics}",
                args.join(", ")
            ),
        )
        .unwrap();
    };
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let size_s = size.to_string();
    write(
        "src",
        &s(&["plugin-src", "raw", &size_s, "0"]),
        publish("raw"),
    );
    write(
        "filter",
        &s(&["plugin-filter", "raw", "clean", &size_s]),
        format!("{}\n{}", subscribe("raw"), publish("clean")),
    );
    let res = result.display().to_string();
    write(
        "sink",
        &s(&["plugin-sink", "clean", &size_s, "10", "200", &res]),
        format!(
            "[needs]\nwrite = [{:?}]\n\n{}",
            d.display().to_string(),
            subscribe("clean")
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
    let _ = fs::remove_dir_all(&d);
    // Full speed, nothing lost or corrupted, every frame read in place.
    for want in [
        "\"frames\": 200",
        "\"gaps\": 0",
        "\"bad\": 0",
        "\"lost\": 0",
        "\"in_place\": true",
    ] {
        assert!(r.contains(want), "{want}: {r}");
    }
}
