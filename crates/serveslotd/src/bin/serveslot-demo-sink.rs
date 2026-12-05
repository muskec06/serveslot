//! Demo chain plugin: reads `demo/count` and writes its pid and the last value
//! to the file named by its first argument. Used by the smoke test.

fn main() -> std::io::Result<()> {
    let report = std::env::args()
        .nth(1)
        .expect("usage: serveslot-demo-sink <report-file>");
    let client = serveslot_sdk::Client::from_env()?;
    let mut input = client.subscriber("demo/count")?;
    let pid = std::process::id();
    let mut buf = [0u8; 8];
    loop {
        input.recv(&mut buf);
        let n = u64::from_le_bytes(buf);
        let tmp = format!("{report}.tmp");
        std::fs::write(&tmp, format!("{pid} {n}\n"))?;
        std::fs::rename(&tmp, &report)?;
    }
}
