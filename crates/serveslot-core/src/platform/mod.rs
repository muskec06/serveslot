//! Operating-system specific parts of the runtime (faz-2/02b), behind one
//! module per concern:
//!
//! - `sandbox`: what a plugin may touch (Linux: Landlock + seccomp; macOS:
//!   Seatbelt);
//! - `limits`: memory/CPU limits (Linux: cgroup v2, else rlimits; macOS:
//!   rlimits);
//! - `child`: preparing the plugin process between fork and exec, probes
//!   for what the system allows, and process housekeeping.
//!
//! The supervisor, the bus and the control channel use only these. The
//! shared-memory, control-socket and wait/wake primitives are in
//! `serveslot_proto::platform`. Other systems fail to compile with a clear
//! error.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::*;

/// The Seatbelt profile generator is plain string building, so it is also
/// compiled (and unit-tested) on Linux.
#[cfg(any(target_os = "macos", test))]
pub(crate) mod seatbelt;

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!(
    "serveslot-core: this operating system is not supported; Linux and macOS only \
     (Windows is planned: docs/plans/)"
);
