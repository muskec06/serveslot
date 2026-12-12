//! The SDK's only `unsafe` code: mapping shared memory and accessing it.
//!
//! Everything else works through [`Mapping`]'s safe methods, which check
//! bounds and alignment before touching memory.

#![allow(unsafe_code)]

use std::io;
use std::sync::atomic::{AtomicU32, AtomicU64};

use serveslot_proto::os::{AsFd, OwnedFd};

/// A shared mapping of a shared memory object (memfd / POSIX shm on Unix,
/// a section on Windows), unmapped on drop.
pub struct Mapping {
    ptr: *mut u8,
    len: usize,
    writable: bool,
}

// SAFETY: the mapping is plain shared memory; all shared accesses go through
// atomics or explicit copies, so moving or sharing the handle between
// threads is no different from sharing it between processes.
unsafe impl Send for Mapping {}
// SAFETY: as for Send above.
unsafe impl Sync for Mapping {}

impl Mapping {
    /// Maps `len` bytes of `fd` (shared). `writable` selects PROT_WRITE.
    pub fn new(fd: impl AsFd, len: usize, writable: bool) -> io::Result<Self> {
        if len == 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "empty mapping"));
        }
        Ok(Self {
            ptr: map(fd.as_fd(), len, writable)?,
            len,
            writable,
        })
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn check(&self, off: usize, len: usize, align: usize) {
        assert!(
            off.checked_add(len).is_some_and(|end| end <= self.len) && off % align == 0,
            "shared memory access out of bounds"
        );
    }

    /// Atomic `u64` at `off` (8-byte aligned).
    pub fn u64_at(&self, off: usize) -> &AtomicU64 {
        self.check(off, 8, 8);
        // SAFETY: in bounds and aligned (mmap returns page-aligned memory);
        // the memory lives as long as `self` and is only accessed atomically
        // at this offset by all parties.
        unsafe { &*(self.ptr.add(off) as *const AtomicU64) }
    }

    /// Atomic `u32` at `off` (4-byte aligned).
    pub fn u32_at(&self, off: usize) -> &AtomicU32 {
        self.check(off, 4, 4);
        // SAFETY: as in `u64_at`.
        unsafe { &*(self.ptr.add(off) as *const AtomicU32) }
    }

    /// Copies `dst.len()` bytes out of the mapping. The source may be
    /// concurrently written by another process; callers validate the copy
    /// (seqlock), so a torn read is detected, not acted upon.
    pub fn read(&self, off: usize, dst: &mut [u8]) {
        self.check(off, dst.len(), 1);
        // SAFETY: in bounds; we never create a reference to the shared bytes,
        // only copy them into memory we own.
        unsafe { std::ptr::copy_nonoverlapping(self.ptr.add(off), dst.as_mut_ptr(), dst.len()) }
    }

    /// Lends `len` bytes at `off` to `f` without copying. The bytes live in
    /// shared memory: callers only lend a slot the publisher has promised
    /// not to write (lossless ring, cursor not yet past it) and re-validate
    /// the slot's stamp afterwards, treating the contents as untrusted input.
    pub fn read_with<R>(&self, off: usize, len: usize, f: impl FnOnce(&[u8]) -> R) -> R {
        self.check(off, len, 1);
        // SAFETY: in bounds and mapped for the lifetime of `self`; the slice
        // does not outlive this call. An honest publisher does not write the
        // slot while it is lent (lossless flow control); a hostile one could,
        // which changes byte values seen through the slice but cannot make
        // the access leave the mapping. Same trust boundary as `read`.
        let slice = unsafe { std::slice::from_raw_parts(self.ptr.add(off), len) };
        lend(slice, f)
    }

    /// `len` bytes at `off` as a shared slice, without copying. Same trust
    /// boundary as [`read_with`](Self::read_with): another process may write
    /// these bytes, so callers re-validate them (slot stamp) and treat the
    /// contents as untrusted input.
    pub fn bytes(&self, off: usize, len: usize) -> &[u8] {
        self.check(off, len, 1);
        // SAFETY: in bounds and mapped for the lifetime of `&self`. Writes by
        // other processes can change byte values seen through the slice but
        // cannot make an access leave the mapping.
        unsafe { std::slice::from_raw_parts(self.ptr.add(off), len) }
    }

    /// `len` bytes at `off` as a mutable slice (writable mappings only).
    /// Taking `&mut self` keeps two such slices from coexisting in this
    /// process; the ring protocol (odd stamp, single publisher) keeps other
    /// writers away from the slot.
    pub fn bytes_mut(&mut self, off: usize, len: usize) -> &mut [u8] {
        assert!(self.writable, "write to read-only mapping");
        self.check(off, len, 1);
        // SAFETY: in bounds and mapped PROT_WRITE for the lifetime of
        // `&mut self`, which also rules out another slice into the mapping
        // from this process for as long as this one lives.
        unsafe { std::slice::from_raw_parts_mut(self.ptr.add(off), len) }
    }

    /// Copies `src` into the mapping (writable mappings only).
    pub fn write(&self, off: usize, src: &[u8]) {
        assert!(self.writable, "write to read-only mapping");
        self.check(off, src.len(), 1);
        // SAFETY: in bounds and mapped PROT_WRITE; we are the only writer of
        // this region (single publisher per topic), readers validate copies.
        unsafe { std::ptr::copy_nonoverlapping(src.as_ptr(), self.ptr.add(off), src.len()) }
    }

    /// Lets `f` fill `len` bytes in place (writable mappings only).
    pub fn write_with<R>(&self, off: usize, len: usize, f: impl FnOnce(&mut [u8]) -> R) -> R {
        assert!(self.writable, "write to read-only mapping");
        self.check(off, len, 1);
        // SAFETY: in bounds and writable; the slot is owned by the single
        // publisher while its stamp is odd, and the slice does not outlive
        // this call.
        let slice = unsafe { std::slice::from_raw_parts_mut(self.ptr.add(off), len) };
        f(slice)
    }
}

/// Calls `f` with `slice` as a function argument. A slice argument carries
/// `noalias` / `readonly` facts the optimiser loses when the closure is
/// inlined next to the raw-pointer construction; without this boundary a
/// byte loop over a lent record ran clearly slower than the same loop over
/// a private copy (Serveslot faz-1/03 measurement).
#[inline(never)]
fn lend<R>(slice: &[u8], f: impl FnOnce(&[u8]) -> R) -> R {
    f(slice)
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: `ptr`/`len` come from a successful mmap and every reference
        // handed out borrows `self`, so none outlive the mapping.
        unmap(self.ptr, self.len);
    }
}

#[cfg(unix)]
fn map(fd: std::os::fd::BorrowedFd<'_>, len: usize, writable: bool) -> io::Result<*mut u8> {
    use rustix::mm::{MapFlags, ProtFlags};
    let size = rustix::fs::fstat(fd)?.st_size;
    if (size as u64) < len as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "shared memory smaller than announced",
        ));
    }
    let prot = if writable {
        ProtFlags::READ | ProtFlags::WRITE
    } else {
        ProtFlags::READ
    };
    // SAFETY: we map a fresh region chosen by the kernel (no fixed
    // address), so no existing Rust object is aliased. The fd's size was
    // checked above and the memfds are sealed against shrinking, so every
    // byte of the mapping stays backed (no SIGBUS).
    let ptr =
        unsafe { rustix::mm::mmap(std::ptr::null_mut(), len, prot, MapFlags::SHARED, fd, 0)? };
    Ok(ptr.cast())
}

#[cfg(unix)]
fn unmap(ptr: *mut u8, len: usize) {
    // SAFETY: `ptr`/`len` come from a successful mmap and no reference into
    // the mapping outlives it (see `Drop`).
    let _ = unsafe { rustix::mm::munmap(ptr.cast(), len) };
}

#[cfg(windows)]
fn map(
    h: std::os::windows::io::BorrowedHandle<'_>,
    len: usize,
    writable: bool,
) -> io::Result<*mut u8> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Memory::{MapViewOfFile, FILE_MAP_READ, FILE_MAP_WRITE};
    let access = if writable {
        FILE_MAP_WRITE
    } else {
        FILE_MAP_READ
    };
    // SAFETY: FFI boundary; a fresh view chosen by the system, so nothing is
    // aliased. A view larger than the section fails, so every byte is
    // backed; a section never shrinks. A handle without write rights (a
    // subscriber's) cannot get a writable view.
    let v = unsafe { MapViewOfFile(h.as_raw_handle().cast(), access, 0, 0, len) };
    if v.Value.is_null() {
        let e = io::Error::last_os_error();
        return Err(io::Error::new(
            e.kind(),
            format!("mapping {len} bytes: {e}"),
        ));
    }
    Ok(v.Value.cast())
}

#[cfg(windows)]
fn unmap(ptr: *mut u8, _len: usize) {
    use windows_sys::Win32::System::Memory::{UnmapViewOfFile, MEMORY_MAPPED_VIEW_ADDRESS};
    // SAFETY: `ptr` is the base of a view from MapViewOfFile and no reference
    // into it outlives it (see `Drop`).
    unsafe {
        UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: ptr.cast() });
    }
}

/// Takes ownership of an fd inherited from the parent process (e.g. the
/// control socket named in `SERVESLOT_CONTROL_FD`).
#[cfg(unix)]
pub fn inherited_fd(raw: i64) -> io::Result<OwnedFd> {
    use std::os::fd::{BorrowedFd, FromRawFd};
    let raw = std::os::fd::RawFd::try_from(raw)
        .ok()
        .filter(|r| *r >= 3)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not an inherited fd"))?;
    // SAFETY: a borrowed view only to ask the kernel whether the fd is open;
    // fcntl(F_GETFD) fails with EBADF otherwise.
    rustix::io::fcntl_getfd(unsafe { BorrowedFd::borrow_raw(raw) })?;
    // SAFETY: the fd is open and, by the inheritance contract, owned by
    // nobody else in this process. Callers must call this once per fd.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

/// Takes ownership of a handle inherited from the parent process (e.g. the
/// control pipe named in `SERVESLOT_CONTROL_FD`, as a decimal value).
#[cfg(windows)]
pub fn inherited_fd(raw: i64) -> io::Result<OwnedFd> {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::Win32::Foundation::GetHandleInformation;
    let h = usize::try_from(raw)
        .ok()
        .filter(|v| *v != 0)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not an inherited handle"))?
        as *mut std::ffi::c_void;
    let mut flags = 0u32;
    // SAFETY: FFI boundary; only asks whether `h` is an open handle.
    if unsafe { GetHandleInformation(h, &mut flags) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the handle is open and, by the inheritance contract, owned by
    // nobody else in this process. Callers must call this once per handle.
    Ok(unsafe { OwnedFd::from_raw_handle(h) })
}
