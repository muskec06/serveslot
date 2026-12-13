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
            || self.cursor.is_some() && !self.lossless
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

/// The handles of a topic as the runtime grants them.
pub struct TopicFds {
    pub ring: OwnedFd,
    pub signal: OwnedFd,
    /// Lossless topics: a publisher gets a read-only view of every
    /// subscriber's cursor page (in slot order), a subscriber with a cursor
    /// its own page, writable (D-088). Empty otherwise.
    pub cursors: Vec<OwnedFd>,
    /// Windows: the topic's wake-up events; without them waits poll.
    #[cfg(windows)]
    pub events: Option<Events>,
}

impl TopicFds {
    /// Ring and signal page only (lossy topics, or no cursors).
    pub fn new(ring: OwnedFd, signal: OwnedFd) -> Self {
        Self {
            ring,
            signal,
            cursors: Vec::new(),
            #[cfg(windows)]
            events: None,
        }
    }
}

struct Shared {
    info: TopicInfo,
    ring: Mapping,
    signal: Mapping,
    /// Mapped cursor pages (see [`TopicFds::cursors`]).
    cursors: Vec<Mapping>,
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
    /// Maps a grant. `publisher`: the ring writable, cursor pages
    /// read-only; a subscriber the other way round (its own page only).
    fn new(fds: TopicFds, info: TopicInfo, publisher: bool) -> io::Result<Self> {
        info.check()?;
        let bad = |why: &str| io::Error::new(io::ErrorKind::InvalidData, why.to_string());
        if fds.cursors.len() > MAX_CURSORS {
            return Err(bad("too many cursor pages"));
        }
        if !publisher && info.cursor.is_some() && fds.cursors.len() != 1 {
            return Err(bad("a lossless subscriber needs its cursor page"));
        }
        let ring = Mapping::new(&fds.ring, info.ring_len as usize, publisher)?;
        let signal = Mapping::new(&fds.signal, info.signal_len as usize, true)?;
        let own = !publisher && info.cursor.is_some();
        let cursors = fds
            .cursors
            .iter()
            .map(|fd| Mapping::new(fd, CURSOR_PAGE_LEN, own))
            .collect::<io::Result<Vec<_>>>()?;
        let shared = Self {
            info,
            ring,
            signal,
            cursors,
            #[cfg(windows)]
            events: false,
        };
        #[cfg(windows)]
        let shared = match fds.events {
            Some(ev) => shared.with_events(ev),
            None => shared,
        };
        Ok(shared)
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
        self.cursors[i].u64_at(CURSOR_OFF)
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

/// Frees a lossless subscriber's cursor page (the runtime calls this when
/// the subscriber's plugin exits, so a dead subscriber cannot stall the
/// publisher) and wakes the publisher.
pub fn release_cursor(signal: impl AsFd, signal_len: u64, page: impl AsFd) -> io::Result<()> {
    if signal_len < SIGNAL_LEN_LOSSLESS as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "bad signal page",
        ));
    }
    Mapping::new(page, CURSOR_PAGE_LEN, true)?
        .u64_at(CURSOR_OFF)
        .store(0, Ordering::SeqCst);
    let m = Mapping::new(signal, signal_len as usize, true)?;
    m.u32_at(SIGNAL_OFF_RELEASE).fetch_add(1, Ordering::SeqCst);
    platform::wake_all(m.u32_at(SIGNAL_OFF_RELEASE));
    Ok(())
}

/// A cursor page's value: next sequence number to read + 1, 0 if free.
pub fn cursor_value(page: impl AsFd) -> io::Result<u64> {
    Ok(Mapping::new(page, CURSOR_PAGE_LEN, false)?
        .u64_at(CURSOR_OFF)
        .load(Ordering::SeqCst))
}

/// Whether a cursor page is held by a reader.
pub fn cursor_in_use(page: impl AsFd) -> io::Result<bool> {
    Ok(cursor_value(page)? != 0)
}

/// Writing end of a topic.
pub struct Publisher {
    s: Shared,
    /// Lossless: highest sequence number + 1 known to be writable.
    limit: u64,
    joins_seen: u32,
    send_timeout: Option<Duration>,
    /// The loan opened by [`begin_loan`](Self::begin_loan): its slot
    /// (`expect` holds the sequence number).
    open_loan: Option<Slot>,
}

impl Publisher {
    /// Maps a topic from the handles the runtime granted.
    pub fn open(fds: TopicFds, info: TopicInfo) -> io::Result<Self> {
        Ok(Self::from_shared(Shared::new(fds, info, true)?))
    }

    /// [`open`](Self::open) with a ring and signal page only (a lossy
    /// topic, or a lossless one nobody reads with a cursor).
    pub fn from_fds(ring: OwnedFd, signal: OwnedFd, info: TopicInfo) -> io::Result<Self> {
        Self::open(TopicFds::new(ring, signal), info)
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
        let mut fds = TopicFds::new(ring, signal);
        fds.events = Some(events);
        Self::open(fds, info)
    }

    fn from_shared(s: Shared) -> Self {
        Self {
            s,
            limit: 0,
            joins_seen: 0,
            send_timeout: None,
            open_loan: None,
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

    /// How far the publisher may write: the lowest `next` of all active
    /// subscribers, but never above `seq` (the record about to be
    /// written), plus capacity. Starting at `seq` makes the `joins` word a
    /// mere hint (faz-8/06b S1): a reader that joins after this scan reads
    /// from `seq` or later, so nothing written below `seq + capacity` can
    /// overwrite it, whatever a co-subscriber does to `joins`. A cursor
    /// that claims to be ahead of `seq` counts as `seq`.
    fn scan(&self, seq: u64) -> u64 {
        let s = &self.s;
        let mut min = seq;
        for i in 0..s.cursors.len() {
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
        let mut early = EarlyWakes::default();
        loop {
            self.limit = self.scan(seq);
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
            if seq >= self.scan(seq) {
                let start = Instant::now();
                platform::wait(s.release(), seen, Some(wait));
                early.note(start.elapsed() < wait && seq >= self.scan(seq));
            }
            s.pwait().fetch_sub(1, Ordering::SeqCst);
            self.joins_seen = s.joins().load(Ordering::SeqCst);
        }
    }

    /// Publishes a record of `len` bytes written in place by `fill`
    /// (no intermediate buffer). On a lossless topic this waits until the
    /// slowest subscriber has released the slot.
    pub fn send_with(&mut self, len: usize, fill: impl FnOnce(&mut [u8])) -> io::Result<u64> {
        let mut loan = self.loan(len)?;
        fill_in_place(&mut loan, fill);
        Ok(loan.commit())
    }

    /// Lends the next slot of the ring for a record of `len` bytes, to be
    /// written in place and published with [`Loan::commit`]. Dropping the
    /// loan publishes nothing (the slot's previous record counts as
    /// overwritten). The slot holds stale bytes of an older record, not
    /// zeros. On a lossless topic this first waits until the slowest
    /// subscriber has released the slot, failing like [`send`](Self::send)
    /// after the send timeout.
    pub fn loan(&mut self, len: usize) -> io::Result<Loan<'_>> {
        if self.open_loan.is_some() {
            return Err(io::Error::other("a loan is open (begin_loan)"));
        }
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
        let off = self.s.slot(seq);
        // Sequence numbers live in shared memory another plugin may corrupt:
        // wrapping arithmetic, never an overflow panic.
        self.s
            .ring
            .u64_at(off + SLOT_OFF_STAMP)
            .store(seq.wrapping_mul(2).wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        Ok(Loan {
            p: self,
            seq,
            off,
            len,
        })
    }
}

impl Publisher {
    /// [`loan`](Self::loan) split over separate calls, for callers that
    /// cannot hold a [`Loan`] (C bindings): lends the slot and keeps it open
    /// until [`commit_loan`](Self::commit_loan) or
    /// [`abort_loan`](Self::abort_loan). Until then `send` and `loan` fail.
    pub fn begin_loan(&mut self, len: usize) -> io::Result<&mut [u8]> {
        let loan = self.loan(len)?;
        let slot = Slot {
            off: loan.off,
            len: loan.len,
            expect: loan.seq,
        };
        // The loan itself ends here unpublished; its slot stays open.
        self.open_loan = Some(slot);
        Ok(self.s.ring.bytes_mut(slot.off + SLOT_HEADER, slot.len))
    }

    /// Publishes the loan opened by [`begin_loan`](Self::begin_loan);
    /// returns its sequence number.
    pub fn commit_loan(&mut self) -> io::Result<u64> {
        let slot = self
            .open_loan
            .take()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no loan is open"))?;
        Ok(Loan {
            p: self,
            seq: slot.expect,
            off: slot.off,
            len: slot.len,
        }
        .commit())
    }

    /// Drops the loan opened by [`begin_loan`](Self::begin_loan) unpublished.
    pub fn abort_loan(&mut self) {
        self.open_loan = None;
    }
}

/// Calls `fill` with the loan's bytes as a function argument: see
/// [`lend`] for why the boundary matters.
#[inline(never)]
fn fill_in_place(loan: &mut [u8], fill: impl FnOnce(&mut [u8])) {
    fill(loan)
}

/// Calls `f` with `slice` as a function argument. A slice argument carries
/// `noalias` / `readonly` facts the optimiser loses when the closure is
/// inlined next to the slice's construction from shared memory; without
/// this boundary a byte loop over a lent record ran clearly slower than
/// the same loop over a private copy (Serveslot faz-1/03 measurement).
#[inline(never)]
fn lend<R>(slice: &[u8], f: impl FnOnce(&[u8]) -> R) -> R {
    f(slice)
}

/// A slot of the ring lent to the publisher, written in place through
/// `DerefMut<Target = [u8]>` and published by [`commit`](Self::commit).
/// Its length is the `len` given to [`Publisher::loan`].
pub struct Loan<'a> {
    p: &'a mut Publisher,
    seq: u64,
    off: usize,
    len: usize,
}

impl Loan<'_> {
    /// The sequence number the record gets when committed.
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// Publishes the record; returns its sequence number.
    pub fn commit(self) -> u64 {
        let s = &self.p.s;
        let seq = self.seq;
        s.ring
            .write(self.off + SLOT_OFF_LEN, &(self.len as u32).to_le_bytes());
        s.ring
            .u64_at(self.off + SLOT_OFF_STAMP)
            .store(seq.wrapping_mul(2).wrapping_add(2), Ordering::Release);
        s.write_seq().store(seq.wrapping_add(1), Ordering::SeqCst);
        s.notify().fetch_add(1, Ordering::SeqCst);
        if s.waiters().load(Ordering::SeqCst) > 0 {
            platform::wake_all(s.notify());
        }
        seq
    }
}

impl std::ops::Deref for Loan<'_> {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        self.p.s.ring.bytes(self.off + SLOT_HEADER, self.len)
    }
}

impl std::ops::DerefMut for Loan<'_> {
    fn deref_mut(&mut self) -> &mut [u8] {
        self.p.s.ring.bytes_mut(self.off + SLOT_HEADER, self.len)
    }
}

/// Where the next record is, validated before reading.
#[derive(Clone, Copy)]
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
    /// The record lent by [`begin_borrow`](Self::begin_borrow).
    open_borrow: Option<Slot>,
}

/// Wait slices of a subscriber. The publisher wakes sleepers only while
/// the shared waiter count is non-zero, and any reader can write that
/// word: a hostile co-subscriber that zeroes it must not stall us. A slice
/// that ends with records waiting (a missed wake-up) drops to the minimum;
/// a quiet one doubles, up to a maximum that keeps an idle subscriber
/// within the idle wake-up budget (D-085).
const SLICE_MIN: Duration = Duration::from_millis(5);
const SLICE_MAX: Duration = Duration::from_secs(4);

/// Wake-ups that ended before their slice with nothing to do (faz-8/06b
/// S3): any plugin on the topic can bump the notify or release word, and
/// each bump ends a wait at once. After [`EarlyWakes::LIMIT`] in a row the
/// waiter sleeps [`SLICE_MIN`] unconditionally, so a forged word costs a
/// few wake-ups per slice, not a busy loop.
#[derive(Default)]
struct EarlyWakes(u32);

impl EarlyWakes {
    const LIMIT: u32 = 8;

    fn note(&mut self, early_and_idle: bool) {
        if !early_and_idle {
            self.0 = 0;
            return;
        }
        self.0 += 1;
        if self.0 >= Self::LIMIT {
            std::thread::sleep(SLICE_MIN);
        }
    }
}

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
        (0..self.s.cursors.len())
            .filter_map(|i| {
                let c = self.s.cursor(i).load(Ordering::Acquire);
                (c != 0).then(|| (i as u32, c - 1))
            })
            .collect()
    }

    /// Maps a topic from the handles the runtime granted. With a cursor
    /// (`info.cursor`, its page in `fds.cursors`) on a lossless topic, the
    /// publisher waits for this subscriber from now on. Without one, any
    /// pages given are read-only views (diagnostics: [`cursors`](Self::cursors)).
    pub fn open(fds: TopicFds, info: TopicInfo) -> io::Result<Self> {
        Ok(Self::from_shared(Shared::new(fds, info, false)?))
    }

    /// [`open`](Self::open) with a ring and signal page only: reads without
    /// a cursor.
    pub fn from_fds(ring: OwnedFd, signal: OwnedFd, info: TopicInfo) -> io::Result<Self> {
        Self::open(TopicFds::new(ring, signal), info)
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
        let mut fds = TopicFds::new(ring, signal);
        fds.events = Some(events);
        Self::open(fds, info)
    }

    fn from_shared(s: Shared) -> Self {
        let info = s.info;
        // Its own page is the only one a subscriber with a cursor maps.
        let cursor = info.cursor.filter(|_| info.lossless).map(|_| 0);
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
            open_borrow: None,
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

    /// Lends the next record in place, without a copy; `None` if nothing
    /// new. The subscriber stays on the record until the borrow is
    /// dropped: on a lossless topic its slot is not released before then,
    /// so the publisher cannot overwrite it; on a lossy topic it can, and
    /// [`Borrowed::intact`] says whether it did. Either way the bytes live
    /// in shared memory a hostile publisher can write at any time: copy
    /// what you validate before relying on it.
    pub fn borrow(&mut self) -> Option<Borrowed<'_>> {
        let slot = self.next_slot()?;
        Some(Borrowed { sub: self, slot })
    }

    /// Blocking [`borrow`](Self::borrow) that gives up after `timeout`.
    pub fn borrow_timeout(&mut self, timeout: Duration) -> Option<Borrowed<'_>> {
        let slot = self.wait_for(timeout, Self::next_slot)?;
        Some(Borrowed { sub: self, slot })
    }

    /// [`borrow_timeout`](Self::borrow_timeout) split over separate calls,
    /// for callers that cannot hold a [`Borrowed`] (C bindings): lends the
    /// next record (`None` after `timeout`) until
    /// [`end_borrow`](Self::end_borrow). Do not read otherwise meanwhile.
    pub fn begin_borrow(&mut self, timeout: Duration) -> io::Result<Option<&[u8]>> {
        if self.open_borrow.is_some() {
            return Err(io::Error::other("a record is borrowed (begin_borrow)"));
        }
        let Some(slot) = self.wait_for(timeout, Self::next_slot) else {
            return Ok(None);
        };
        self.open_borrow = Some(slot);
        Ok(Some(self.s.ring.bytes(slot.off + SLOT_HEADER, slot.len)))
    }

    /// Moves past the record lent by [`begin_borrow`](Self::begin_borrow):
    /// `true` if it was intact, `false` if the publisher overwrote it
    /// meanwhile (counted as lost).
    pub fn end_borrow(&mut self) -> io::Result<bool> {
        let slot = self
            .open_borrow
            .take()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no record is borrowed"))?;
        if slot.expect != self.next.wrapping_mul(2).wrapping_add(2) {
            // Read past it otherwise in the meantime: already moved on.
            return Ok(false);
        }
        let ok = self.still_valid(&slot);
        self.advance(u64::from(!ok));
        Ok(ok)
    }

    /// Hands the next record to `f`; `None` if nothing new. On a lossless
    /// subscriber the record is lent in place, without a copy (a
    /// [`borrow`](Self::borrow) released when `f` returns); otherwise it is
    /// copied into an internal buffer first, so `f` only sees a record that
    /// was not overwritten while being read.
    /// A lent slice stays in shared memory that the publisher can write:
    /// an honest one never does while it is lent, but a hostile one can
    /// change it under `f`, so copy what you validate before relying on it.
    pub fn try_recv_with<R>(&mut self, f: impl FnOnce(&[u8]) -> R) -> Option<R> {
        let mut f = Some(f);
        self.attempt_with(&mut f)
    }

    fn attempt_with<R, F: FnOnce(&[u8]) -> R>(&mut self, f: &mut Option<F>) -> Option<R> {
        if self.cursor.is_some() {
            let b = self.borrow()?;
            // Only a misbehaving publisher rewrites a lent slot: the call
            // happens anyway, and dropping the borrow counts it as lost.
            return Some(lend(&b, f.take()?));
        }
        loop {
            let slot = self.next_slot()?;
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
        let mut early = EarlyWakes::default();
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
                early.note(
                    start.elapsed() < slice
                        && self.s.write_seq().load(Ordering::SeqCst) <= self.next,
                );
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

/// A record lent in place by [`Subscriber::borrow`], read through
/// `Deref<Target = [u8]>`. Dropping it moves the subscriber past the
/// record (and, on a lossless topic, releases the slot to the publisher);
/// a record found overwritten at that point counts as lost.
pub struct Borrowed<'a> {
    sub: &'a mut Subscriber,
    slot: Slot,
}

impl Borrowed<'_> {
    /// Whether the slot still holds this record: `false` once the
    /// publisher has started overwriting it (a lossy topic that wrapped
    /// around, or a misbehaving publisher). Check it after reading; bytes
    /// read before a `true` answer were the record's.
    pub fn intact(&self) -> bool {
        self.sub.still_valid(&self.slot)
    }
}

impl std::ops::Deref for Borrowed<'_> {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        self.sub
            .s
            .ring
            .bytes(self.slot.off + SLOT_HEADER, self.slot.len)
    }
}

impl Drop for Borrowed<'_> {
    fn drop(&mut self) {
        let torn = !self.intact();
        self.sub.advance(u64::from(torn));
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

    /// A lossless topic with `subs` subscribers (cursor slots 0..subs),
    /// each with its own cursor page; also returns the signal page and the
    /// pages (the runtime's handles).
    fn lossless(cap: u32, subs: usize) -> (Publisher, Vec<Subscriber>, OwnedFd, Vec<OwnedFd>) {
        let (ring, sig, mut info) = topic(16, cap);
        info.lossless = true;
        let pages: Vec<OwnedFd> = (0..subs)
            .map(|_| platform::shared_memory("c", CURSOR_PAGE_LEN as u64, false).unwrap())
            .collect();
        let subs = (0..subs)
            .map(|i| {
                let info = TopicInfo {
                    cursor: Some(i as u32),
                    ..info
                };
                let mut fds = TopicFds::new(ring.try_clone().unwrap(), sig.try_clone().unwrap());
                fds.cursors.push(pages[i].try_clone().unwrap());
                Subscriber::open(fds, info).unwrap()
            })
            .collect();
        let keep = sig.try_clone().unwrap();
        let mut fds = TopicFds::new(ring, sig);
        fds.cursors = pages.iter().map(|p| p.try_clone().unwrap()).collect();
        (Publisher::open(fds, info).unwrap(), subs, keep, pages)
    }

    /// A subscriber writes only its own cursor page: forging the page of
    /// another reader is impossible (it has no handle to it), and writing
    /// its own just holds back the publisher (D-088).
    #[test]
    fn a_subscriber_maps_only_its_own_cursor() {
        let (_p, subs, _sig, _pages) = lossless(4, 3);
        for s in &subs {
            assert_eq!(s.s.cursors.len(), 1);
        }
    }

    #[test]
    fn lossless_publisher_waits_for_the_slowest_subscriber() {
        let (mut p, mut subs, _sig, _pages) = lossless(4, 2);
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
        let (mut p, subs, _sig, _pages) = lossless(8, 3);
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
        let (mut p, mut subs, sig, pages) = lossless(4, 2);
        p.set_send_timeout(Some(Duration::from_millis(20)));
        for i in 0u64..4 {
            p.send(&i.to_le_bytes()).unwrap();
        }
        while subs[0].try_recv(&mut [0u8; 16]).is_some() {}
        // The runtime frees the slot of a dead subscriber...
        release_cursor(&sig, SIGNAL_LEN_LOSSLESS as u64, &pages[1]).unwrap();
        std::mem::forget(subs.pop());
        p.send(b"x").unwrap();
        // ... and a dropped one frees its own.
        let (mut p, mut subs, _sig, _pages) = lossless(4, 1);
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

    #[test]
    fn a_loaned_record_reads_back_through_the_copying_reader() {
        let (mut p, mut subs) = pair(8, 1);
        let mut loan = p.loan(5).unwrap();
        assert_eq!(loan.len(), 5);
        loan.copy_from_slice(b"hello");
        // Not visible before commit.
        assert_eq!(subs[0].pending(), 0);
        assert_eq!(loan.commit(), 0);
        let mut buf = [0u8; 16];
        assert_eq!(subs[0].try_recv(&mut buf), Some(5));
        assert_eq!(&buf[..5], b"hello");
        // A dropped loan publishes nothing; the next one reuses its seq.
        let _ = p.loan(3).unwrap();
        assert_eq!(subs[0].try_recv(&mut buf), None);
        let mut loan = p.loan(3).unwrap();
        loan.copy_from_slice(b"abc");
        assert_eq!(loan.seq(), 1);
        loan.commit();
        let b = subs[0].borrow().unwrap();
        assert_eq!(&*b, b"abc");
        assert!(b.intact());
        drop(b);
        assert!(subs[0].borrow().is_none());
        assert_eq!(subs[0].lost(), 0);
        assert!(p.loan(17).is_err());
    }

    #[test]
    fn an_overwritten_borrow_is_not_intact() {
        let (mut p, mut subs) = pair(2, 1);
        p.send(b"first").unwrap();
        let b = subs[0].borrow().unwrap();
        assert_eq!(&*b, b"first");
        assert!(b.intact());
        drop(b);
        p.send(b"second").unwrap();
        let s = &mut subs[0];
        let b = s.borrow().unwrap();
        // The lossy publisher wraps around onto the lent slot.
        p.send(b"x").unwrap();
        p.send(b"y").unwrap();
        assert!(!b.intact());
        drop(b);
        assert_eq!(s.lost(), 1);
        let mut buf = [0u8; 16];
        assert_eq!(s.try_recv(&mut buf), Some(1));
        assert_eq!(&buf[..1], b"x");
    }

    #[test]
    fn a_lossless_borrow_holds_its_slot_until_dropped() {
        let (mut p, mut subs, _sig, _pages) = lossless(2, 1);
        p.set_send_timeout(Some(Duration::from_millis(20)));
        p.send(b"a").unwrap();
        p.send(b"b").unwrap();
        let b = subs[0].borrow().unwrap();
        assert_eq!(&*b, b"a");
        assert_eq!(
            p.loan(1).err().map(|e| e.kind()),
            Some(io::ErrorKind::TimedOut)
        );
        drop(b);
        p.loan(1).unwrap().commit();
        assert_eq!(subs[0].lost(), 0);
    }

    #[test]
    fn a_plugin_dying_mid_borrow_does_not_hold_the_cursor() {
        let (mut p, mut subs, sig, pages) = lossless(2, 1);
        p.set_send_timeout(Some(Duration::from_millis(20)));
        p.send(b"a").unwrap();
        p.send(b"b").unwrap();
        let mut s = subs.pop().unwrap();
        // Death mid-borrow: no destructor runs, neither the borrow's nor
        // the subscriber's.
        std::mem::forget(s.borrow().unwrap());
        std::mem::forget(s);
        assert!(p.send(b"c").is_err());
        // The runtime frees the cursor of the dead plugin.
        release_cursor(&sig, SIGNAL_LEN_LOSSLESS as u64, &pages[0]).unwrap();
        p.send(b"c").unwrap();
        p.send(b"d").unwrap();
    }

    #[test]
    fn blocking_borrow_wakes_across_threads() {
        let (mut p, mut subs, _sig, _pages) = lossless(4, 1);
        let mut s = subs.pop().unwrap();
        let h = std::thread::spawn(move || {
            let mut sum = 0u64;
            for _ in 0..1000 {
                let b = s.borrow_timeout(Duration::from_secs(5)).expect("woken");
                sum += u64::from_le_bytes(b[..8].try_into().unwrap());
            }
            (sum, s.lost())
        });
        p.set_send_timeout(Some(Duration::from_secs(5)));
        for i in 0u64..1000 {
            let mut l = p.loan(8).unwrap();
            l.copy_from_slice(&i.to_le_bytes());
            l.commit();
        }
        assert_eq!(h.join().unwrap(), (999 * 1000 / 2, 0));
    }

    #[test]
    fn split_loan_and_borrow_round_trip() {
        let (mut p, mut subs, _sig, _pages) = lossless(2, 1);
        p.set_send_timeout(Some(Duration::from_millis(20)));
        p.begin_loan(3).unwrap().copy_from_slice(b"abc");
        assert!(p.send(b"x").is_err(), "send while a loan is open");
        assert!(p.begin_loan(1).is_err());
        assert_eq!(p.commit_loan().unwrap(), 0);
        assert!(p.commit_loan().is_err());
        p.begin_loan(1).unwrap()[0] = b'z';
        p.abort_loan();
        let s = &mut subs[0];
        assert_eq!(s.begin_borrow(Duration::ZERO).unwrap(), Some(&b"abc"[..]));
        assert!(s.begin_borrow(Duration::ZERO).is_err());
        assert!(s.end_borrow().unwrap());
        assert!(s.end_borrow().is_err());
        assert_eq!(s.begin_borrow(Duration::ZERO).unwrap(), None);
        // The open borrow holds the slot of a lossless topic.
        p.send(b"1").unwrap();
        p.send(b"2").unwrap();
        assert!(s.begin_borrow(Duration::ZERO).unwrap().is_some());
        assert!(p.send(b"3").is_err());
        s.end_borrow().unwrap();
        p.send(b"3").unwrap();
        assert_eq!(s.lost(), 0);
    }
}
