//! Convenience SDK for Rust plugins. Plugins do not need it: any executable
//! that speaks the protocol over the inherited control socket is a plugin.
//!
//! ```no_run
//! let client = serveslot_sdk::Client::from_env()?;
//! let mut out = client.publisher("meter/raw")?;
//! out.send(b"hello")?;
//! # Ok::<(), std::io::Error>(())
//! ```
//!
//! Large records can skip the copies: write the ring slot in place and read
//! it where it lies.
//!
//! ```no_run
//! # let client = serveslot_sdk::Client::from_env()?;
//! let mut out = client.publisher("video/frame")?;
//! let mut slot = out.loan(1 << 20)?; // waits for room on a lossless topic
//! slot.fill(0x80); // stale bytes of an older record until written
//! slot.commit();
//!
//! let mut input = client.subscriber("video/frame")?;
//! if let Some(frame) = input.borrow_timeout(std::time::Duration::from_secs(1)) {
//!     let sum: u64 = frame.iter().map(|&b| u64::from(b)).sum();
//!     // Lossy topic: the publisher may have overwritten the record meanwhile.
//!     if frame.intact() {
//!         println!("{sum}");
//!     }
//! } // dropping the borrow moves on (and frees the slot on a lossless topic)
//! # Ok::<(), std::io::Error>(())
//! ```

mod client;
mod devices;
pub mod map;
mod ring;
mod sys;

pub use client::Client;
pub use devices::{DeviceInfo, Gpio, I2c, Serial};
#[cfg(windows)]
pub use ring::Events;
pub use ring::{
    cursor_in_use, cursor_value, release_cursor, Borrowed, Loan, Publisher, Subscriber, TopicFds,
    TopicInfo,
};
pub use serveslot_proto::msg::{Backend, DeviceKind};
pub use serveslot_proto::PROTOCOL_VERSION;

/// Returns the SDK version string.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert!(!super::version().is_empty());
    }
}
