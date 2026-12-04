//! Plain wasmtime guest: the host writes into a buffer it got from `alloc`,
//! calls `filter` (in place) and reads the buffer back.

#[path = "../../../src/filter_fn.rs"]
#[allow(dead_code)]
mod filter_fn;

/// Returns a buffer of `len` bytes in linear memory (leaked: one per run).
#[no_mangle]
pub extern "C" fn alloc(len: u32) -> u32 {
    let v = vec![0u8; len as usize].leak();
    v.as_mut_ptr() as u32
}

/// Filters `len` bytes at `ptr` in place.
///
/// # Safety
/// `ptr..ptr+len` must be a buffer returned by `alloc`.
#[no_mangle]
pub unsafe extern "C" fn filter(ptr: u32, len: u32) {
    let buf = core::slice::from_raw_parts_mut(ptr as *mut u8, len as usize);
    filter_fn::filter_in_place(buf);
}
