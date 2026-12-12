//! Convenience SDK for Rust plugins. Plugins do not need it: any executable
//! that speaks the protocol over the inherited control socket is a plugin.
//!
//! ```no_run
//! let client = serveslot_sdk::Client::from_env()?;
//! let mut out = client.publisher("meter/raw")?;
//! out.send(b"hello")?;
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
