//! Packet format of the in-memory I2C and GPIO test doubles. Each request
//! and reply is one `SOCK_SEQPACKET` packet.
//!
//! I2C request: `u8 op, u16 addr, u16 len, data` — `op` 1 = write `data`,
//! 2 = read `len` bytes. GPIO request: `u8 op, u16 index, u8 value` —
//! `op` 3 = get, 4 = set. Reply: `u8 status` then data (reads/gets).

pub const OP_I2C_WRITE: u8 = 1;
pub const OP_I2C_READ: u8 = 2;
pub const OP_GPIO_GET: u8 = 3;
pub const OP_GPIO_SET: u8 = 4;

pub const STATUS_OK: u8 = 0;
/// No device answered at that address (like `EREMOTEIO`).
pub const STATUS_NACK: u8 = 1;
/// The address or line is not in the plugin's manifest.
pub const STATUS_DENIED: u8 = 2;
pub const STATUS_BAD_REQUEST: u8 = 3;

/// Largest data payload of one request.
pub const MAX_DATA: usize = 256;
