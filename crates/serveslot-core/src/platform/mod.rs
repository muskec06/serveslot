//! Operating-system specific parts of the runtime (faz-2/02b), behind one
//! module per concern:
//!
//! - `sandbox`: what a plugin may touch (Linux: Landlock + seccomp);
//! - `limits`: memory/CPU limits (Linux: cgroup v2, else rlimits);
//! - `child`: preparing the plugin process between fork and exec, probes
//!   for what the system allows, and process housekeeping.
//!
//! The supervisor, the bus and the control channel use only these. The
//! shared-memory, control-socket and wait/wake primitives are in
//! `serveslot_proto::platform`. Linux is implemented; other systems fail to
//! compile with a clear error until their implementation lands
//! (macOS: faz-2/03..05).

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(target_os = "linux"))]
compile_error!(
    "serveslot-core: this operating system is not supported yet; Linux only for now \
     (macOS is in progress: docs/steps/faz-2/)"
);
