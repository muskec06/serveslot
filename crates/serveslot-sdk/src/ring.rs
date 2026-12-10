//! Topic rings: [`Publisher`] and [`Subscriber`].
//!
//! Single writer, many readers, fixed-size records, sequence numbers.
//!
//! - **Lossy** (default): when the ring is full the oldest record is
//!   overwritten; readers that fall behind skip ahead and count what they
//!   missed ([`Subscriber::lost`]).
//! - **Lossless** (`lossless = true` in the publisher's manifest): each
//!   subscriber announces how far it has read in a cursor slot of the signal
//!   page; the publisher waits for the slowest one instead of overwriting.
//!   Because a slot is not rewritten while a subscriber still needs it,
//!   [`Subscriber::recv_with`] can lend the record in place (zero copy).
//!
//! Data does not pass through the runtime or the kernel.

use serveslot_proto::os::{AsFd, OwnedFd};
use std::io;
use std::sync::atomic::{fence, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serveslot_proto::layout::{self, *};
use serveslot_proto::msg::Flow;
use serveslot_proto::platform;

use crate::map::Mapping;

/// Parameters of a topic as granted by the runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TopicInfo {
    pub record_size: u32,
    pub capacity: u32,
    pub ring_len: u64,
    pub signal_len: u64,
    /// The publisher waits for subscribers instead of overwriting.
    pub lossless: bool,
    /// The subscriber's cursor slot (lossless topics; `None` reads lossy).
    pub cursor: Option<u32>,
}

impl TopicInfo {
    /// Applies the flow control of a protocol 4 grant.
    pub fn with_flow(mut self, flow: Option<Flow>) -> Self {
        if let Some(f) = flow {
            self.lossless = f.lossless;
            self.cursor = (f.cursor != Flow::NO_CURSOR).then_some(f.cursor);
        }
        self
    }

    fn check(&self) -> io::Result<()> {
        let needed = layout::ring_len(self.record_size, self.capacity) as u64;
        let signal = if self.lossless {
            SIGNAL_LEN_LOSSLESS
        } else {
            SIGNAL_LEN
        };
        if self.record_size == 0
            || self.capacity == 0
            || self.ring_len < needed
            || self.signal_len < signal as u64
            || self.cursor.is_some_and(|c| c as usize >= MAX_CURSORS)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "bad topic parameters",
            ));
        }
        Ok(())
    }
}

/// Windows: the topic's wake-up events (for the notify and the release
/// word), granted with the ring and signal page (faz-3/03, D-036).
#[cfg(windows)]
pub type Events = [OwnedFd; 2];

struct Shared {
    info: TopicInfo,
    ring: Mapping,
    signal: Mapping,
    /// Windows: events registered for this mapping's words.
    #[cfg(windows)]
    events: bool,
}

#[cfg(windows)]
impl Drop for Shared {
    /// Unregisters the words before the mapping (their address) goes away.
    fn drop(&mut self) {
        if self.events {
            platform::unregister_waker(self.notify());
            platform::unregister_waker(self.release());
        }
    }
}

impl Shared {
    fn new(ring: OwnedFd, signal: OwnedFd, info: TopicInfo, writable: bool) -> io::Result<Self> {
        info.check()?;
        let ring = Mapping::new(&ring, info.ring_len as usize, writable)?;
        let signal = Mapping::new(&signal, info.signal_len as usize, true)?;
        Ok(Self {
            info,
            ring,
            signal,
            #[cfg(windows)]
            events: false,
        })
    }

    #[cfg(windows)]
    fn with_events(mut self, events: Events) -> Self {
        let [notify, release] = events;
        platform::register_waker(self.notify(), notify);
        platform::register_waker(self.release(), release);
        self.events = true;
        self
    }

    fn write_seq(&self) -> &AtomicU64 {
        self.ring.u64_at(OFF_WRITE_SEQ)
    }

    fn notify(&self) -> &AtomicU32 {
        self.signal.u32_at(SIGNAL_OFF_NOTIFY)
    }

    fn waiters(&self) -> &AtomicU32 {
        self.signal.u32_at(SIGNAL_OFF_WAITERS)
    }

    fn release(&self) -> &AtomicU32 {
        self.signal.u32_at(SIGNAL_OFF_RELEASE)
    }

    fn pwait(&self) -> &AtomicU32 {
        self.signal.u32_at(SIGNAL_OFF_PWAIT)
    }

    fn joins(&self) -> &AtomicU32 {
        self.signal.u32_at(SIGNAL_OFF_JOINS)
    }

    fn cursor(&self, i: usize) -> &AtomicU64 {
        self.signal.u64_at(cursor_offset(i))
    }

    fn slot(&self, seq: u64) -> usize {
        slot_offset(self.info.record_size, self.info.capacity, seq)
    }
}

/// Wakes a publisher waiting for room (after a cursor moved or was freed).
fn wake_publisher(signal: &Mapping) {
    if signal.u32_at(SIGNAL_OFF_PWAIT).load(Ordering::SeqCst) > 0 {
        let release = signal.u32_at(SIGNAL_OFF_RELEASE);
        release.fetch_add(1, Ordering::SeqCst);
        platform::wake_all(release);
    }
}

/// Frees cursor slot `index` of a lossless topic (the runtime calls this
/// when the subscriber's plugin exits, so a dead subscriber cannot stall
/// the publisher) and wakes the publisher.
pub fn release_cursor(signal: impl AsFd, signal_len: u64, index: u32) -> io::Result<()> {
    if index as usize >= MAX_CURSORS || signal_len < SIGNAL_LEN_LOSSLESS as u64 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad cursor"));
    }
    let m = Mapping::new(signal, signal_len as usize, true)?;
    m.u64_at(cursor_offset(index as usize))
        .store(0, Ordering::SeqCst);
    m.u32_at(SIGNAL_OFF_RELEASE).fetch_add(1, Ordering::SeqCst);
    platform::wake_all(m.u32_at(SIGNAL_OFF_RELEASE));
    Ok(())
}

/// Whether cursor slot `index` of a lossless topic is held by a reader.
pub fn cursor_in_use(signal: impl AsFd, signal_len: u64, index: u32) -> io::Result<bool> {
    if index as usize >= MAX_CURSORS || signal_len < SIGNAL_LEN_LOSSLESS as u64 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad cursor"));
    }
    let m = Mapping::new(signal, signal_len as usize, false)?;
    Ok(m.u64_at(cursor_offset(index as usize))
        .load(Ordering::SeqCst)
        != 0)
}

/// Writing end of a topic.
pub struct Publisher {
    s: Shared,
    /// Lossless: highest sequence number + 1 known to be writable.
    limit: u64,
    joins_seen: u32,
    send_timeout: Option<Duration>,
}

impl Publisher {
    /// Maps a topic from the fds the runtime granted.
    pub fn from_fds(ring: OwnedFd, signal: OwnedFd, info: TopicInfo) -> io::Result<Self> {
        Ok(Self::from_shared(Shared::new(ring, signal, info, true)?))
    }

    /// Windows: [`from_fds`](Self::from_fds) with the topic's wake-up
    /// events; without them waits poll.
    #[cfg(windows)]
    pub fn from_handles(
        ring: OwnedFd,
        signal: OwnedFd,
        events: Events,
        info: TopicInfo,
    ) -> io::Result<Self> {
        Ok(Self::from_shared(
            Shared::new(ring, signal, info, true)?.with_events(events),
        ))
    }

    fn from_shared(s: Shared) -> Self {
        Self {
            s,
            limit: 0,
            joins_seen: 0,
            send_timeout: None,
        }
    }

    pub fn record_size(&self) -> usize {
        self.s.info.record_size as usize
    }

    /// Whether this topic is lossless (sends wait for slow subscribers).
    pub fn is_lossless(&self) -> bool {
        self.s.info.lossless
    }

    /// Lossless topics: how long a send may wait for room before failing
    /// with [`io::ErrorKind::TimedOut`] (nothing is written then). `None`
    /// (default) waits as long as it takes.
    pub fn set_send_timeout(&mut self, timeout: Option<Duration>) {
        self.send_timeout = timeout;
    }

    /// Publishes one record; returns its sequence number.
    pub fn send(&mut self, data: &[u8]) -> io::Result<u64> {
        self.send_with(data.len(), |buf| buf.copy_from_slice(data))
    }

    /// Lowest `next` of all active subscribers plus capacity.
    fn scan(&self) -> u64 {
        let s = &self.s;
        let n = (s.signal.u32_at(SIGNAL_OFF_NCURSORS).load(Ordering::Relaxed) as usize)
            .min(MAX_CURSORS);
        let mut min = u64::MAX;
        for i in 0..n {
            let c = s.cursor(i).load(Ordering::SeqCst);
            if c != 0 {
                min = min.min(c - 1);
            }
        }
        min.saturating_add(u64::from(s.info.capacity))
    }

    /// Lossless: waits until slot `seq` is no longer needed by anyone.
    fn wait_room(&mut self, seq: u64) -> io::Result<()> {
        let joins = self.s.joins().load(Ordering::SeqCst);
        if joins == self.joins_seen && seq < self.limit {
            return Ok(());
        }
        self.joins_seen = joins;
        let deadline = self.send_timeout.map(|t| Instant::now() + t);
        loop {
            self.limit = self.scan();
            if seq < self.limit {
                return Ok(());
            }
            let mut wait = Duration::from_millis(100);
            if let Some(d) = deadline {
                let left = d.checked_duration_since(Instant::now()).ok_or_else(|| {
                    io::Error::new(io::ErrorKind::TimedOut, "subscribers did not keep up")
                })?;
                wait = wait.min(left);
            }
            let s = &self.s;
            s.pwait().fetch_add(1, Ordering::SeqCst);
            let seen = s.release().load(Ordering::SeqCst);
            // Re-check after announcing ourselves: a subscriber that moved
            // its cursor either is visible here or sees the waiter.
            if seq >= self.scan() {
                platform::wait(s.release(), seen, Some(wait));
            }
            s.pwait().fetch_sub(1, Ordering::SeqCst);
            self.joins_seen = s.joins().load(Ordering::SeqCst);
        }
    }

    /// Publishes a record of `len` bytes written in place by `fill`
    /// (no intermediate buffer). On a lossless topic this waits until the
    /// slowest subscriber has released the slot.
    pub fn send_with(&mut self, len: usize, fill: impl FnOnce(&mut [u8])) -> io::Result<u64> {
        if len > self.record_size() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("record of {len} bytes exceeds {}", self.record_size()),
            ));
        }
        let seq = self.s.write_seq().load(Ordering::Relaxed);
        if self.s.info.lossless {
            self.wait_room(seq)?;
        }
        let s = &self.s;
        let off = s.slot(seq);
        let stamp = s.ring.u64_at(off + SLOT_OFF_STAMP);
        // Sequence numbers live in shared memory another plugin may corrupt:
        // wrapping arithmetic, never an overflow panic.
        stamp.store(seq.wrapping_mul(2).wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        s.ring
            .write(off + SLOT_OFF_LEN, &(len as u32).to_le_bytes());
        s.ring.write_with(off + SLOT_HEADER, len, fill);
        stamp.store(seq.wrapping_mul(2).wrapping_add(2), Ordering::Release);
        s.write_seq().store(seq.wrapping_add(1), Ordering::SeqCst);
        s.notify().fetch_add(1, Ordering::SeqCst);
        if s.waiters().load(Ordering::SeqCst) > 0 {
            platform::wake_all(s.notify());
        }
        Ok(seq)
    }
}

/// Where the next record is, validated before reading.
struct Slot {
    off: usize,
    len: usize,
    expect: u64,
}

/// Reading end of a topic. Starts at the newest record: it sees only what
/// is published after it subscribed.
pub struct Subscriber {
    s: Shared,
    next: u64,
    lost: u64,
    cursor: Option<usize>,
    scratch: Vec<u8>,
    /// Longest sleep without a wake-up; see [`SLICE_MIN`].
    slice: Duration,
}

/// Wait slices of a subscriber. The publisher wakes sleepers only while
/// the shared waiter count is non-zero, and any reader can write that
/// word: a hostile co-subscriber that zeroes it must not stall us. A slice
/// that ends with records waiting (a missed wake-up) drops to the minimum;
/// a quiet one doubles, up to a maximum that keeps an idle subscriber
/// within the idle wake-up budget (D-085).
const SLICE_MIN: Duration = Duration::from_millis(5);
const SLICE_MAX: Duration = Duration::from_secs(4);

impl Subscriber {
    /// Maps a topic from the fds the runtime granted (ring may be read-only).
    /// Records published on the topic so far (the publisher's sequence
    /// number; observability, faz-5/03).
    pub fn published(&self) -> u64 {
        self.s.write_seq().load(Ordering::Acquire)
    }

    /// Lossless topics: `(cursor slot, next sequence it will read)` for
    /// every slot a subscriber holds; empty for lossy topics.
    pub fn cursors(&self) -> Vec<(u32, u64)> {
        if !self.s.info.lossless {
            return Vec::new();
        }
        (0..MAX_CURSORS)
            .filter_map(|i| {
                let c = self.s.cursor(i).load(Ordering::Acquire);
                (c != 0).then(|| (i as u32, c - 1))
            })
            .collect()
    }

    /// With a cursor on a lossless topic, the publisher waits for this
    /// subscriber from now on.
    pub fn from_fds(ring: OwnedFd, signal: OwnedFd, info: TopicInfo) -> io::Result<Self> {
        Ok(Self::from_shared(Shared::new(ring, signal, info, false)?))
    }

    /// Windows: [`from_fds`](Self::from_fds) with the topic's wake-up
    /// events; without them waits poll.
    #[cfg(windows)]
    pub fn from_handles(
        ring: OwnedFd,
        signal: OwnedFd,
        events: Events,
        info: TopicInfo,
    ) -> io::Result<Self> {
        Ok(Self::from_shared(
            Shared::new(ring, signal, info, false)?.with_events(events),
        ))
    }

    fn from_shared(s: Shared) -> Self {
        let info = s.info;
        let cursor = info.cursor.filter(|_| info.lossless).map(|c| c as usize);
        let mut next = s.write_seq().load(Ordering::SeqCst);
        if let Some(c) = cursor {
            // Hold back the publisher at a lower bound first, announce the
            // join (the publisher rescans cursors), then start at the newest
            // record: no slot we are told to read can be overwritten.
            s.cursor(c).store(next.wrapping_add(1), Ordering::SeqCst);
            s.joins().fetch_add(1, Ordering::SeqCst);
            next = s.write_seq().load(Ordering::SeqCst);
            s.cursor(c).store(next.wrapping_add(1), Ordering::SeqCst);
            wake_publisher(&s.signal);
        }
        Self {
            s,
            next,
            lost: 0,
            cursor,
            scratch: Vec::new(),
            slice: SLICE_MIN,
        }
    }

    pub fn record_size(&self) -> usize {
        self.s.info.record_size as usize
    }

    /// Whether the publisher waits for this subscriber (lossless topic and a
    /// cursor slot): [`recv_with`](Self::recv_with) then reads in place.
    pub fn is_lossless(&self) -> bool {
        self.cursor.is_some()
    }

    /// Records skipped because they were overwritten before being read.
    pub fn lost(&self) -> u64 {
        self.lost
    }

    /// Records published but not yet read (lower bound if lagging).
    pub fn pending(&self) -> u64 {
        self.s
            .write_seq()
            .load(Ordering::Acquire)
            .saturating_sub(self.next)
    }

    /// Finds the next complete record, skipping (and counting) overwritten ones.
    fn next_slot(&mut self) -> Option<Slot> {
        let cap = u64::from(self.s.info.capacity);
        loop {
            let s = &self.s;
            let w = s.write_seq().load(Ordering::Acquire);
            if self.next >= w {
                return None;
            }
            if w - self.next > cap {
                self.lost += w - cap - self.next;
                self.next = w - cap;
            }
            let off = s.slot(self.next);
            let expect = self.next.wrapping_mul(2).wrapping_add(2);
            if s.ring.u64_at(off + SLOT_OFF_STAMP).load(Ordering::Acquire) != expect {
                // Already overwritten (or being overwritten) by a newer record.
                self.advance(1);
                continue;
            }
            let mut len = [0u8; 4];
            s.ring.read(off + SLOT_OFF_LEN, &mut len);
            let len = (u32::from_le_bytes(len) as usize).min(self.record_size());
            return Some(Slot { off, len, expect });
        }
    }

    /// Whether the slot still holds the record it held in `next_slot`.
    fn still_valid(&self, slot: &Slot) -> bool {
        fence(Ordering::Acquire);
        self.s
            .ring
            .u64_at(slot.off + SLOT_OFF_STAMP)
            .load(Ordering::Relaxed)
            == slot.expect
    }

    /// Moves past the current record, counting it lost unless `read`, and
    /// releases its slot to a lossless publisher.
    fn advance(&mut self, lost: u64) {
        self.lost += lost;
        self.next += 1;
        if let Some(c) = self.cursor {
            self.s
                .cursor(c)
                .store(self.next.wrapping_add(1), Ordering::SeqCst);
            wake_publisher(&self.s.signal);
        }
    }

    /// Copies the next record into `buf` (truncated to `buf.len()`) and
    /// returns its full length; `None` if nothing new.
    pub fn try_recv(&mut self, buf: &mut [u8]) -> Option<usize> {
        loop {
            let slot = self.next_slot()?;
            let n = slot.len.min(buf.len());
            self.s.ring.read(slot.off + SLOT_HEADER, &mut buf[..n]);
            if !self.still_valid(&slot) {
                self.advance(1);
                continue;
            }
            self.advance(0);
            return Some(slot.len);
        }
    }

    /// Hands the next record to `f`; `None` if nothing new. On a lossless
    /// subscriber the record is lent in place, without a copy, and its slot
    /// is released when `f` returns; otherwise it is copied into an internal
    /// buffer first (a lossy slot may be overwritten while being read).
    pub fn try_recv_with<R>(&mut self, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        let mut f = Some(f);
        self.attempt_with(&mut f)
    }

    fn attempt_with<R, F: FnOnce(&[u8]) -> R>(&mut self, f: &mut Option<F>) -> Option<R> {
        loop {
            let slot = self.next_slot()?;
            if self.cursor.is_some() {
                let call = f.take()?;
                let r = self
                    .s
                    .ring
                    .read_with(slot.off + SLOT_HEADER, slot.len, call);
                // Only a misbehaving publisher rewrites a lent slot: the call
                // has happened, so count the record as lost but return.
                let torn = !self.still_valid(&slot);
                self.advance(u64::from(torn));
                return Some(r);
            }
            if self.scratch.len() < self.record_size() {
                self.scratch.resize(self.record_size(), 0);
            }
            self.s
                .ring
                .read(slot.off + SLOT_HEADER, &mut self.scratch[..slot.len]);
            if !self.still_valid(&slot) {
                self.advance(1);
                continue;
            }
            self.advance(0);
            let call = f.take()?;
            return Some(call(&self.scratch[..slot.len]));
        }
    }

    /// Blocks until a record arrives.
    pub fn recv(&mut self, buf: &mut [u8]) -> usize {
        loop {
            if let Some(n) = self.recv_timeout(buf, Duration::from_secs(3600)) {
                return n;
            }
        }
    }

    /// Like [`recv`](Self::recv) but gives up after `timeout`.
    pub fn recv_timeout(&mut self, buf: &mut [u8], timeout: Duration) -> Option<usize> {
        self.wait_for(timeout, |s| s.try_recv(buf))
    }

    /// Blocking [`try_recv_with`](Self::try_recv_with).
    pub fn recv_with<R>(&mut self, f: impl FnOnce(&[u8]) -> R) -> R {
        let mut f = Some(f);
        loop {
            if let Some(r) = self.wait_for(Duration::from_secs(3600), |s| s.attempt_with(&mut f)) {
                return r;
            }
        }
    }

    /// [`recv_with`](Self::recv_with) that gives up after `timeout`.
    pub fn recv_with_timeout<R>(
        &mut self,
        timeout: Duration,
        f: impl FnOnce(&[u8]) -> R,
    ) -> Option<R> {
        let mut f = Some(f);
        self.wait_for(timeout, |s| s.attempt_with(&mut f))
    }

    fn wait_for<R>(
        &mut self,
        timeout: Duration,
        mut attempt: impl FnMut(&mut Self) -> Option<R>,
    ) -> Option<R> {
        let deadline = Instant::now() + timeout;
        loop {
            let seen = self.s.notify().load(Ordering::SeqCst);
            if let Some(r) = attempt(self) {
                return Some(r);
            }
            let left = deadline.checked_duration_since(Instant::now())?;
            self.s.waiters().fetch_add(1, Ordering::SeqCst);
            // Re-check after announcing ourselves so a concurrent send
            // either sees the waiter or is visible here.
            if self.s.write_seq().load(Ordering::SeqCst) <= self.next {
                let slice = left.min(self.slice);
                let start = Instant::now();
                platform::wait(self.s.notify(), seen, Some(slice));
                if start.elapsed() >= slice {
                    self.slice = if self.s.write_seq().load(Ordering::SeqCst) > self.next {
                        SLICE_MIN
                    } else {
                        (self.slice * 2).min(SLICE_MAX)
                    };
                }
            }
            self.s.waiters().fetch_sub(1, Ordering::SeqCst);
        }
    }
}

impl Drop for Subscriber {
    /// A lossless subscriber stops holding back the publisher.
    fn drop(&mut self) {
        if let Some(c) = self.cursor {
            self.s.cursor(c).store(0, Ordering::SeqCst);
            self.s.release().fetch_add(1, Ordering::SeqCst);
            platform::wake_all(self.s.release());
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Creates a ring the way the runtime does, for in-process tests.
    pub fn topic(record_size: u32, capacity: u32) -> (OwnedFd, OwnedFd, TopicInfo) {
        let info = TopicInfo {
            record_size,
            capacity,
            ring_len: layout::ring_len(record_size, capacity) as u64,
            signal_len: SIGNAL_LEN_LOSSLESS as u64,
            ..TopicInfo::default()
        };
        let ring = platform::shared_memory("t", info.ring_len, false).unwrap();
        let sig = platform::shared_memory("s", info.signal_len, false).unwrap();
        (ring, sig, info)
    }

    fn pair(cap: u32, subs: usize) -> (Publisher, Vec<Subscriber>) {
        let (ring, sig, info) = topic(16, cap);
        let subs = (0..subs)
            .map(|_| {
                Subscriber::from_fds(ring.try_clone().unwrap(), sig.try_clone().unwrap(), info)
                    .unwrap()
            })
            .collect();
        (Publisher::from_fds(ring, sig, info).unwrap(), subs)
    }

    #[test]
    fn one_publisher_three_subscribers_in_order() {
        let (mut p, mut subs) = pair(8, 3);
        for i in 0u64..5 {
            p.send(&i.to_le_bytes()).unwrap();
        }
        for s in &mut subs {
            let mut buf = [0u8; 16];
            for i in 0u64..5 {
                assert_eq!(s.try_recv(&mut buf), Some(8));
                assert_eq!(u64::from_le_bytes(buf[..8].try_into().unwrap()), i);
            }
            assert_eq!(s.try_recv(&mut buf), None);
            assert_eq!(s.lost(), 0);
        }
    }

    #[test]
    fn slow_subscriber_counts_lost_and_reads_newest() {
        let (mut p, mut subs) = pair(8, 1);
        for i in 0u64..24 {
            p.send(&i.to_le_bytes()).unwrap();
        }
        let s = &mut subs[0];
        let mut buf = [0u8; 16];
        let mut got = Vec::new();
        while s.try_recv(&mut buf).is_some() {
            got.push(u64::from_le_bytes(buf[..8].try_into().unwrap()));
        }
        assert_eq!(got, (16..24).collect::<Vec<_>>());
        assert_eq!(s.lost(), 16);
    }

    #[test]
    fn subscriber_starts_at_newest() {
        let (ring, sig, info) = topic(16, 8);
        let mut p =
            Publisher::from_fds(ring.try_clone().unwrap(), sig.try_clone().unwrap(), info).unwrap();
        p.send(b"old").unwrap();
        let mut s = Subscriber::from_fds(ring, sig, info).unwrap();
        let mut buf = [0u8; 16];
        assert_eq!(s.try_recv(&mut buf), None);
        p.send(b"new").unwrap();
        assert_eq!(s.try_recv(&mut buf), Some(3));
        assert_eq!(&buf[..3], b"new");
    }

    #[test]
    fn oversized_record_is_rejected() {
        let (mut p, _) = pair(8, 0);
        assert!(p.send(&[0u8; 17]).is_err());
    }

    #[test]
    fn zeroed_waiter_count_does_not_stall_a_subscriber() {
        // A hostile co-subscriber keeps the waiter count at zero, so the
        // publisher never wakes anyone: the subscriber must still progress.
        let (mut p, mut subs) = pair(64, 2);
        let hostile = subs.pop().unwrap();
        let mut s = subs.pop().unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop2 = stop.clone();
        let zeroer = std::thread::spawn(move || {
            while !stop2.load(Ordering::Relaxed) {
                hostile.s.waiters().store(0, Ordering::SeqCst);
                std::hint::spin_loop();
            }
        });
        let reader = std::thread::spawn(move || {
            let mut buf = [0u8; 16];
            let start = Instant::now();
            loop {
                s.recv_timeout(&mut buf, Duration::from_secs(10))
                    .expect("subscriber stalled");
                if u64::from_le_bytes(buf[..8].try_into().unwrap()) == 299 {
                    return start.elapsed();
                }
            }
        });
        std::thread::sleep(Duration::from_millis(20));
        for i in 0u64..300 {
            p.send(&i.to_le_bytes()).unwrap();
            std::thread::sleep(Duration::from_millis(1));
        }
        let took = reader.join().unwrap();
        stop.store(true, Ordering::Relaxed);
        zeroer.join().unwrap();
        assert!(took < Duration::from_secs(5), "took {took:?}");
    }

    #[test]
    fn blocking_recv_wakes_across_threads() {
        let (mut p, subs) = pair(64, 3);
        let handles: Vec<_> = subs
            .into_iter()
            .map(|mut s| {
                std::thread::spawn(move || {
                    let mut buf = [0u8; 16];
                    let mut received = 0u64;
                    loop {
                        // A lost wakeup would hang here; fail instead.
                        s.recv_timeout(&mut buf, Duration::from_secs(5))
                            .expect("subscriber was not woken");
                        received += 1;
                        if u64::from_le_bytes(buf[..8].try_into().unwrap()) == 999 {
                            return received + s.lost();
                        }
                    }
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(20));
        for i in 0u64..1000 {
            p.send(&i.to_le_bytes()).unwrap();
            if i % 32 == 0 {
                std::thread::sleep(Duration::from_micros(200));
            }
        }
        for h in handles {
            assert_eq!(h.join().unwrap(), 1000);
        }
    }

    #[test]
    fn recv_timeout_expires() {
        let (_p, mut subs) = pair(8, 1);
        let t = Instant::now();
        assert_eq!(
            subs[0].recv_timeout(&mut [0u8; 16], Duration::from_millis(30)),
            None
        );
        assert!(t.elapsed() >= Duration::from_millis(30));
    }

    /// A hostile publisher may write anything into the ring: subscribers
    /// must neither panic nor return more than a record.
    #[test]
    fn garbage_ring_never_panics_a_subscriber() {
        let (p, mut subs) = pair(8, 1);
        let mut x: u64 = 0x5eed_0007;
        let mut buf = [0u8; 64];
        for round in 0..20_000 {
            for _ in 0..4 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let off = ((x as usize >> 8) % (p.s.ring.len() - 8)) & !7;
                let v = match round % 4 {
                    0 => u64::MAX - (x & 0xff),
                    _ => x,
                };
                p.s.ring.u64_at(off).store(v, Ordering::Relaxed);
            }
            for _ in 0..16 {
                match subs[0].try_recv(&mut buf) {
                    Some(n) => assert!(n <= 16),
                    None => break,
                }
            }
        }
    }

    /// A lossless topic with `subs` subscribers (cursor slots 0..subs).
    fn lossless(cap: u32, subs: usize) -> (Publisher, Vec<Subscriber>, OwnedFd) {
        let (ring, sig, mut info) = topic(16, cap);
        info.lossless = true;
        Mapping::new(&sig, info.signal_len as usize, true)
            .unwrap()
            .u32_at(SIGNAL_OFF_NCURSORS)
            .store(subs as u32, Ordering::SeqCst);
        let subs = (0..subs)
            .map(|i| {
                let info = TopicInfo {
                    cursor: Some(i as u32),
                    ..info
                };
                Subscriber::from_fds(ring.try_clone().unwrap(), sig.try_clone().unwrap(), info)
                    .unwrap()
            })
            .collect();
        let keep = sig.try_clone().unwrap();
        (Publisher::from_fds(ring, sig, info).unwrap(), subs, keep)
    }

    #[test]
    fn lossless_publisher_waits_for_the_slowest_subscriber() {
        let (mut p, mut subs, _sig) = lossless(4, 2);
        p.set_send_timeout(Some(Duration::from_millis(20)));
        for i in 0u64..4 {
            p.send(&i.to_le_bytes()).unwrap();
        }
        // Ring full: nobody has read anything yet.
        let e = p.send(b"x").unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        // The fast subscriber reading everything is not enough.
        let mut buf = [0u8; 16];
        while subs[0].try_recv(&mut buf).is_some() {}
        assert!(p.send(b"x").is_err());
        // The slow one releases one slot: exactly one more send fits.
        assert_eq!(subs[1].try_recv_with(|b| b.len()), Some(8));
        p.send(&4u64.to_le_bytes()).unwrap();
        assert!(p.send(b"x").is_err());
        for s in &mut subs {
            assert_eq!(s.lost(), 0);
        }
    }

    #[test]
    fn lossless_read_in_place_sees_every_record_across_threads() {
        let (mut p, subs, _sig) = lossless(8, 3);
        let handles: Vec<_> = subs
            .into_iter()
            .map(|mut s| {
                std::thread::spawn(move || {
                    for i in 0u64..20_000 {
                        let v = s
                            .recv_with_timeout(Duration::from_secs(5), |b| {
                                u64::from_le_bytes(b[..8].try_into().unwrap())
                            })
                            .expect("subscriber was not woken");
                        assert_eq!(v, i);
                        if i % 1000 == 0 {
                            std::thread::sleep(Duration::from_millis(1));
                        }
                    }
                    s.lost()
                })
            })
            .collect();
        p.set_send_timeout(Some(Duration::from_secs(5)));
        for i in 0u64..20_000 {
            p.send(&i.to_le_bytes()).unwrap();
        }
        for h in handles {
            assert_eq!(h.join().unwrap(), 0);
        }
    }

    #[test]
    fn released_cursor_unblocks_the_publisher() {
        let (mut p, mut subs, sig) = lossless(4, 2);
        p.set_send_timeout(Some(Duration::from_millis(20)));
        for i in 0u64..4 {
            p.send(&i.to_le_bytes()).unwrap();
        }
        while subs[0].try_recv(&mut [0u8; 16]).is_some() {}
        // The runtime frees the slot of a dead subscriber...
        release_cursor(&sig, SIGNAL_LEN_LOSSLESS as u64, 1).unwrap();
        std::mem::forget(subs.pop());
        p.send(b"x").unwrap();
        // ... and a dropped one frees its own.
        let (mut p, mut subs, _sig) = lossless(4, 1);
        p.set_send_timeout(Some(Duration::from_millis(20)));
        for _ in 0..4 {
            p.send(b"y").unwrap();
        }
        drop(subs.pop());
        p.send(b"y").unwrap();
    }

    #[test]
    fn lossy_recv_with_copies() {
        let (mut p, mut subs) = pair(8, 1);
        assert!(!subs[0].is_lossless());
        p.send(b"abc").unwrap();
        assert_eq!(subs[0].try_recv_with(|b| b.to_vec()), Some(b"abc".to_vec()));
        assert_eq!(subs[0].try_recv_with(|b| b.len()), None);
    }
}
