//! Serveslot runtime library: everything `serveslotd` does, testable in-process.

pub mod bus;
pub mod control;
pub mod devices;
#[doc(hidden)]
pub mod fuzz;
pub mod install;
pub mod logfile;
pub mod manifest;
pub mod osutil;
pub mod package;
pub mod platform;
pub mod selfupdate;
pub mod sha256;
pub mod sign;
pub mod supervisor;

// Kept at their old paths.
pub use platform::{limits, sandbox};
