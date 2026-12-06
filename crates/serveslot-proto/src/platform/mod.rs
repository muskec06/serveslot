//! Operating-system primitives the protocol, the SDK and the runtime build
//! on, behind one interface (faz-2/02a):
//!
//! - [`control_pair`], [`SEND_FLAGS`], [`RECV_FLAGS`]: the control socket
//!   (message boundaries kept, fds passed with `SCM_RIGHTS`, close-on-exec,
//!   no `SIGPIPE`);
//! - [`shared_memory`], [`shared_memory_ro`]: an anonymous, fixed-size
//!   shared memory object handed to plugins as an fd (and a read-only fd
//!   of the same object for subscribers);
//! - [`wait`] and [`wake_all`]: block on a 32-bit word in shared memory
//!   until it changes (futex-like), across processes.
//!
//! Linux, macOS (faz-2/03) and Windows (faz-3/02a: named pipe, sections,
//! handle duplication; see `windows`) are implemented; other systems fail
//! to compile with a clear error.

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

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
compile_error!(
    "serveslot: this operating system is not supported yet (Linux, macOS and Windows only)"
);
