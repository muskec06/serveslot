//! Operating-system primitives the protocol, the SDK and the runtime build
//! on, behind one interface (faz-2/02a):
//!
//! - [`control_pair`], [`SEND_FLAGS`], [`RECV_FLAGS`]: the control socket
//!   (message boundaries kept, fds passed with `SCM_RIGHTS`, close-on-exec,
//!   no `SIGPIPE`);
//! - [`shared_memory`]: an anonymous, fixed-size shared memory object
//!   handed to plugins as an fd;
//! - [`wait`] and [`wake_all`]: block on a 32-bit word in shared memory
//!   until it changes (futex-like), across processes.
//!
//! Linux is implemented; other systems fail to compile with a clear error
//! until their implementation lands (macOS: faz-2/03).

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(not(target_os = "linux"))]
compile_error!(
    "serveslot: this operating system is not supported yet; Linux only for now \
     (macOS is in progress: docs/steps/faz-2/)"
);
