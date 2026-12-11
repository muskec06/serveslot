//! Shared-memory layout of one topic.
//!
//! A topic uses two memfds, plus one per lossless subscriber:
//! - **ring**: a header and `capacity` fixed-size slots. Only the publisher
//!   maps it writable; subscribers get a read-only fd.
//! - **signal**: words every party may write: a notification counter
//!   (futex word) and the number of sleeping subscribers; for lossless
//!   topics also a release counter (the publisher's futex word), the number
//!   of waiting publishers and a join counter. All are hints: a forged
//!   value costs wake-ups, never records (readers and the publisher sleep
//!   in bounded slices).
//! - **cursor page** (lossless, layout 2, D-088): one per subscriber, the
//!   only memory a subscriber writes that the publisher trusts. Writable by
//!   that subscriber alone; the publisher maps every page read-only, so one
//!   subscriber cannot move another's cursor.
//!
//! Signal page:
//! ```text
//! 0   u32 notify   4  u32 waiters   8  u32 release   12 u32 publisher waiting
//! 16  u32 joins
//! ```
//! Every word is a hint that any reader can forge: `joins` only makes a
//! publisher rescan early. A publisher never writes past the lowest cursor
//! it saw or the record it is about to write, plus capacity, so a missed
//! join cannot let it overwrite what a new reader expects.
//!
//! Ring header (all little-endian, native atomics):
//! ```text
//! 0   u32 magic  u32 layout version  u32 record_size  u32 capacity
//! 64  u64 write_seq   (sequence number of the next record to be written)
//! ```
//! Slot `seq % capacity` at `HEADER_LEN + index * slot_stride`:
//! ```text
//! 0   u64 stamp  (2*seq+1 while being written, 2*seq+2 when complete)
//! 8   u32 len
//! 16  data[record_size]
//! ```
//! Readers trust `record_size`/`capacity` from the runtime's grant message,
//! never from the header, so a corrupt header cannot make them read out of
//! bounds.

pub const RING_MAGIC: u32 = 0x4553_4c52; // "ESLR"
pub const LAYOUT_VERSION: u32 = 2;
pub const HEADER_LEN: usize = 128;
pub const OFF_MAGIC: usize = 0;
pub const OFF_LAYOUT: usize = 4;
pub const OFF_RECORD_SIZE: usize = 8;
pub const OFF_CAPACITY: usize = 12;
pub const OFF_WRITE_SEQ: usize = 64;
pub const SLOT_HEADER: usize = 16;
pub const SLOT_OFF_STAMP: usize = 0;
pub const SLOT_OFF_LEN: usize = 8;

pub const SIGNAL_OFF_NOTIFY: usize = 0;
pub const SIGNAL_OFF_WAITERS: usize = 4;
pub const SIGNAL_OFF_RELEASE: usize = 8;
pub const SIGNAL_OFF_PWAIT: usize = 12;
pub const SIGNAL_OFF_JOINS: usize = 16;
/// Lossless subscribers per topic (each has its own cursor page).
pub const MAX_CURSORS: usize = 64;
/// Minimum signal length.
pub const SIGNAL_LEN: usize = 64;
/// Minimum signal length of a lossless topic (layout 2: the cursors moved
/// out of the signal page, D-088).
pub const SIGNAL_LEN_LOSSLESS: usize = SIGNAL_LEN;
/// A lossless subscriber's cursor page: one `u64` at offset 0, the next
/// sequence number it will read plus 1 (0 = no subscriber). Only that
/// subscriber maps it writable; the publisher maps every page read-only.
pub const CURSOR_PAGE_LEN: usize = 64;
/// Offset of the cursor in its page.
pub const CURSOR_OFF: usize = 0;

/// Target ring size used to pick a default capacity.
pub const DEFAULT_RING_BYTES: usize = 256 * 1024;

const fn round_up(v: usize, to: usize) -> usize {
    v.div_ceil(to) * to
}

/// Bytes between slots (cache-line aligned).
pub const fn slot_stride(record_size: u32) -> usize {
    round_up(SLOT_HEADER + record_size as usize, 64)
}

/// Ring length in bytes, before rounding to the page size.
pub const fn ring_len(record_size: u32, capacity: u32) -> usize {
    HEADER_LEN + capacity as usize * slot_stride(record_size)
}

/// Offset of the slot holding sequence number `seq`.
pub const fn slot_offset(record_size: u32, capacity: u32, seq: u64) -> usize {
    HEADER_LEN + (seq % capacity as u64) as usize * slot_stride(record_size)
}

/// Power-of-two slot count near [`DEFAULT_RING_BYTES`], within 8..=1024.
pub fn default_capacity(record_size: u32) -> u32 {
    let fit = (DEFAULT_RING_BYTES / slot_stride(record_size)).max(1);
    let pow2 = 1usize << (usize::BITS - 1 - fit.leading_zeros());
    pow2.clamp(8, 1024) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strides_are_cache_aligned() {
        assert_eq!(slot_stride(8), 64);
        assert_eq!(slot_stride(48), 64);
        assert_eq!(slot_stride(49), 128);
        assert_eq!(slot_stride(1024), 1088);
    }

    #[test]
    fn capacity_is_bounded_power_of_two() {
        assert_eq!(default_capacity(8), 1024);
        assert_eq!(default_capacity(1024), 128);
        assert_eq!(default_capacity(65536), 8);
        assert_eq!(slot_offset(8, 4, 5), HEADER_LEN + 64);
    }
}
