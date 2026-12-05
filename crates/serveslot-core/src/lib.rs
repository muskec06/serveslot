//! Serveslot runtime library: everything `serveslotd` does, testable in-process.

pub mod bus;
pub mod control;
pub mod devices;
pub mod install;
pub mod limits;
pub mod logfile;
pub mod manifest;
pub mod package;
pub mod sandbox;
pub mod selfupdate;
pub mod sha256;
pub mod sign;
pub mod supervisor;
