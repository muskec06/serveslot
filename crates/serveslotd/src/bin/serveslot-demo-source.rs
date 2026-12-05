//! Demo chain plugin: publishes an increasing counter on `demo/count`.
//! Used by the smoke test; not part of the product.

fn main() -> std::io::Result<()> {
    let client = serveslot_sdk::Client::from_env()?;
    let mut out = client.publisher("demo/count")?;
    println!("ready source pid {}", std::process::id());
    let mut n: u64 = 0;
    loop {
        out.send(&n.to_le_bytes())?;
        n += 1;
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
