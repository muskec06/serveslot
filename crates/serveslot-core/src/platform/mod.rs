//! Operating-system specific parts of the runtime (faz-2/02b), behind one
//! module per concern:
//!
//! - `sandbox`: what a plugin may touch (Linux: Landlock + seccomp; macOS:
//!   Seatbelt; Windows: AppContainer, faz-3/04);
//! - `limits`: memory/CPU limits (Linux: cgroup v2, else rlimits; macOS:
//!   rlimits);
//! - `child`: preparing the plugin process between fork and exec (Windows:
//!   `CreateProcessW` into a Job object), probes for what the system
//!   allows, and process housekeeping;
//! - `Group`: the running plugin (Unix: its process group; Windows: its
//!   Job object).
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

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(unix)]
mod unix_group;
#[cfg(unix)]
pub use unix_group::Group;

/// The Seatbelt profile generator is plain string building, so it is also
/// compiled (and unit-tested) on Linux (its tests use Unix paths).
#[cfg(any(target_os = "macos", all(test, unix)))]
pub(crate) mod seatbelt;

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
compile_error!(
    "serveslot-core: this operating system is not supported; Linux, macOS and Windows only"
);
