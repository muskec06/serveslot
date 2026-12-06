//! Every path moves records end to end (small run; numbers are not checked).

use std::process::Command;

#[test]
fn all_paths_deliver_small_records() {
    let out_file =
        std::env::temp_dir().join(format!("serveslot-bench-{}.json", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_serveslot-bench"))
        .args(["--quick", "--reps", "1", "--sizes", "4k,1m", "--out"])
        .arg(&out_file)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json = std::fs::read_to_string(&out_file).unwrap();
    let _ = std::fs::remove_file(&out_file);
    // macOS has no SOCK_SEQPACKET for Unix sockets: that path is skipped.
    let seqpacket = cfg!(target_os = "linux");
    let paths: &[&str] = if cfg!(windows) {
        &[
            "afunix-stream",
            "tcp-loopback",
            "named-pipe",
            "ring-copy",
            "ring",
            "ring-lossless",
        ]
    } else {
        &["unix-stream", "pipe", "ring-copy", "ring", "shm-inplace"]
    };
    for p in paths
        .iter()
        .copied()
        .chain(seqpacket.then_some("unix-seqpacket"))
    {
        assert!(json.contains(&format!("\"path\": \"{p}\"")), "{p} missing");
    }
    assert!(!json.contains("\"failed\""));
    if seqpacket {
        // 1 MiB does not fit one seqpacket message with default socket buffers.
        assert!(json.contains("\"status\": \"unsupported\""));
    } else {
        assert!(!json.contains("\"path\": \"unix-seqpacket\""));
    }
}

#[test]
fn grpc_paths_deliver_records() {
    let out = Command::new(env!("CARGO_BIN_EXE_serveslot-bench"))
        .args([
            "--quick",
            "--reps",
            "1",
            "--sizes",
            "64k",
            "--paths",
            "grpc-unary,grpc-stream",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        text.lines().filter(|l| l.starts_with("grpc-")).count(),
        4,
        "{text}"
    );
}

#[test]
fn wasm_plumbing_runs() {
    // Without --guests: hand-written WAT module, Extism skipped.
    let out = Command::new(env!("CARGO_BIN_EXE_serveslot-bench"))
        .args(["wasm", "--quick", "--reps", "1", "--sizes", "64k"])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    for v in [
        "native-inproc",
        "wasmtime-full",
        "wasmtime-compute",
        if cfg!(windows) {
            "serveslot-process-lossless"
        } else {
            "serveslot-process-shm-inplace"
        },
    ] {
        assert!(text.contains(v), "{v} missing:\n{text}");
    }
}

#[cfg(unix)]
#[test]
fn media_pipeline_runs_on_every_path() {
    let out_file = std::env::temp_dir().join(format!("serveslot-pipe-{}.json", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_serveslot-bench"))
        .args([
            "pipeline", "--size", "65536", "--frames", "40", "--reps", "1", "--fps", "0,200",
            "--out",
        ])
        .arg(&out_file)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json = std::fs::read_to_string(&out_file).unwrap();
    let _ = std::fs::remove_file(&out_file);
    assert!(!json.contains("\"failed\""), "{text}");
    assert_eq!(json.matches("\"status\": \"ok\"").count(), 14, "{text}");
}

#[test]
fn fan_out_delivers_to_every_consumer() {
    let out = Command::new(env!("CARGO_BIN_EXE_serveslot-bench"))
        .args([
            "fanout",
            "--size",
            "64k",
            "--records",
            "300",
            "--reps",
            "1",
            "--consumers",
            "1,3",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && !text.contains("failed"),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(text.lines().count(), 1 + 4 * 2, "{text}");
}

#[test]
fn fan_out_through_the_lossless_topic() {
    let out = Command::new(env!("CARGO_BIN_EXE_serveslot-bench"))
        .args([
            "fanout",
            "--paths",
            "ring-lossless",
            "--size",
            "64k",
            "--records",
            "300",
            "--reps",
            "1",
            "--consumers",
            "1,3",
        ])
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && !text.contains("failed"),
        "{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(text.lines().count(), 1 + 2, "{text}");
}
