//! Wire protocol shared by the runtime and plugins.
//!
//! - [`msg`]: control messages and their length-prefixed binary encoding.
//! - [`wire`]: sending/receiving messages (and file descriptors) over the
//!   plugin's control socket.
//! - [`platform`]: OS primitives (control socket, shared memory, wait/wake).
//! - [`os`]: the capability type (fd on Unix, handle on Windows) under one name.
//! - [`layout`]: byte layout of the shared-memory topic rings.

pub mod fake;
pub mod layout;
pub mod msg;
pub mod os;
pub mod platform;
pub mod wire;

/// Protocol version spoken over the plugin control socket. Version 4 adds
/// flow control to `Granted`; the runtime still serves version 3 plugins
/// (lossy, as before).
pub const PROTOCOL_VERSION: u32 = 4;

/// Oldest protocol version the runtime still serves.
pub const PROTOCOL_VERSION_MIN: u32 = 3;

/// Environment variable holding the control socket's fd number (on
/// Windows: the control pipe's handle value, in decimal).
pub const CONTROL_FD_ENV: &str = "SERVESLOT_CONTROL_FD";

/// Environment variable holding the plugin's name.
pub const PLUGIN_NAME_ENV: &str = "SERVESLOT_PLUGIN";
