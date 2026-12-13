# SPDX-License-Identifier: AGPL-3.0-only
# Copyright (C) 2026 muskec06 (https://github.com/muskec06/serveslot)
"""Serveslot plugin client in pure Python (standard library only).

Copy this file next to your plugin. See docs/PROTOCOL.md.

    import serveslot_plugin
    c = serveslot_plugin.Client()                  # handshake, receives devices
    sub = c.subscribe("sensor/raw")
    data = sub.recv(timeout=1.0)           # bytes, or None on timeout
    pub = c.publish("filter/clean")
    pub.send(b"...")
    fd = c.device_fd("serial", "/dev/ttyS1")
    sock = c.connect("broker:1883")        # a socket.socket

On Windows the control channel is a named pipe handle and topics are
section handles mapped with MapViewOfFile (ctypes, kernel32); waiters
sleep on the topic's event in slices of at most 2 ms (D-036).

Python has no atomic read-modify-write on shared memory of its own: a
subscriber counts itself in the shared waiter counter with an atomic add
from the OS (Linux: FUTEX_WAKE_OP, macOS: OSAtomicAdd32Barrier), so it
never undoes another reader's count (faz-8/05a). Elsewhere (Windows,
where every waiter sleeps in 2 ms slices anyway) the add is plain; a lost
update there only delays a wake-up, never loses data. The counters of a
lossless topic (joins, release) are plain writes too: any write changes
the value a waiter compares against.

Lossless topics (protocol 5): a subscriber announces how far it has read
in its own cursor page (only it can write it); `send` waits for the
slowest reader (`timeout`: give up with TimeoutError, nothing written).
`close` frees the cursor.
"""

import ctypes
import mmap
import os
import platform
import socket
import struct
import time

__version__ = "0.1.0"  # Serveslot version (docs/VERSIONING.md)
PROTOCOL_VERSION = 5
MAX_FRAME = 4096
HEADER = 128
OFF_WRITE_SEQ = 64
MAX_CURSORS = 64  # lossless readers per topic, each with its own cursor page
SIGNAL_LEN_LOSSLESS = 64
CURSOR_PAGE = 64
MAX_FDS = 4 + MAX_CURSORS  # ring, signal, two Windows events, cursor pages
NO_CURSOR = 0xFFFFFFFF

HELLO, WELCOME, OPEN, GRANTED, ERROR, DEVICE, CONNECT, CONNECTED = 1, 2, 3, 4, 5, 6, 7, 8
KINDS = {"serial": 0, "i2c": 1, "gpio": 2}

_WINDOWS = os.name == "nt"
_DARWIN = platform.system() == "Darwin"
_FUTEX = None if _DARWIN or _WINDOWS else {
    "x86_64": 202, "aarch64": 98, "armv7l": 240, "armv6l": 240, "i686": 240
}.get(platform.machine())
_FUTEX_WAIT, _FUTEX_WAKE = 0, 1
_libc = None if _WINDOWS else ctypes.CDLL(None, use_errno=True)
if _WINDOWS:
    from ctypes import wintypes as _wt

    _k32 = ctypes.WinDLL("kernel32", use_last_error=True)
    for _name, _args, _ret in [
        ("MapViewOfFile", [_wt.HANDLE, _wt.DWORD, _wt.DWORD, _wt.DWORD, ctypes.c_size_t], ctypes.c_void_p),
        ("CloseHandle", [_wt.HANDLE], _wt.BOOL),
        ("ResetEvent", [_wt.HANDLE], _wt.BOOL),
        ("SetEvent", [_wt.HANDLE], _wt.BOOL),
        ("WaitForSingleObject", [_wt.HANDLE, _wt.DWORD], _wt.DWORD),
        ("ReadFile", [_wt.HANDLE, ctypes.c_void_p, _wt.DWORD, ctypes.POINTER(_wt.DWORD), ctypes.c_void_p], _wt.BOOL),
        ("WriteFile", [_wt.HANDLE, ctypes.c_void_p, _wt.DWORD, ctypes.POINTER(_wt.DWORD), ctypes.c_void_p], _wt.BOOL),
    ]:
        getattr(_k32, _name).argtypes = _args
        getattr(_k32, _name).restype = _ret
    _FILE_MAP_WRITE, _FILE_MAP_READ = 0x2, 0x4
    _WAIT_SLICE_MS = 2
# macOS: __ulock_wait/__ulock_wake on the shared word (libSystem).
_UL_COMPARE_AND_WAIT_SHARED, _ULF_WAKE_ALL = 3, 0x100
# Longest sleep without a wake-up (covers a lost waiter-count update).
POLL_FALLBACK = 0.05


class Error(OSError):
    """Refused by the runtime; `code` is the protocol error code."""

    def __init__(self, code, message):
        errno_ = {3: 13, 4: 2, 6: 111}.get(code, 71)  # EACCES, ENOENT, ECONNREFUSED, EPROTO
        super().__init__(errno_, message)
        self.code = code


class _Timespec(ctypes.Structure):
    _fields_ = [("tv_sec", ctypes.c_long), ("tv_nsec", ctypes.c_long)]


def _futex(addr, op, val, timeout=None):
    if _DARWIN:
        if op == _FUTEX_WAIT:
            us = 0 if timeout is None else min(max(int(timeout * 1e6), 1), 0xFFFFFFFF)
            _libc.__ulock_wait(ctypes.c_uint32(_UL_COMPARE_AND_WAIT_SHARED), ctypes.c_void_p(addr),
                               ctypes.c_uint64(val), ctypes.c_uint32(us))
        else:
            _libc.__ulock_wake(ctypes.c_uint32(_UL_COMPARE_AND_WAIT_SHARED | _ULF_WAKE_ALL),
                               ctypes.c_void_p(addr), ctypes.c_uint64(0))
        return
    if _FUTEX is None:
        if op == _FUTEX_WAIT:
            time.sleep(min(timeout or POLL_FALLBACK, POLL_FALLBACK))
        return
    ts = None
    if timeout is not None:
        ts = ctypes.byref(_Timespec(int(timeout), int((timeout % 1) * 1e9)))
    _libc.syscall(ctypes.c_long(_FUTEX), ctypes.c_void_p(addr), op, ctypes.c_uint32(val), ts, None, 0)


_FUTEX_WAKE_OP = 5
_ATOMIC_ADD = None
if _FUTEX is not None:
    def _ATOMIC_ADD(addr, delta):  # noqa: N802
        # FUTEX_OP_ADD on uaddr2 (the word itself), atomically in the
        # kernel; nobody sleeps on this word, so the wake part is moot.
        op = (1 << 28) | ((delta & 0xFFF) << 12)
        return _libc.syscall(ctypes.c_long(_FUTEX), ctypes.c_void_p(addr), _FUTEX_WAKE_OP,
                             ctypes.c_uint32(0), ctypes.c_void_p(0), ctypes.c_void_p(addr),
                             ctypes.c_uint32(op)) >= 0
elif _DARWIN and hasattr(_libc, "OSAtomicAdd32Barrier"):
    _libc.OSAtomicAdd32Barrier.argtypes = [ctypes.c_int32, ctypes.c_void_p]
    _libc.OSAtomicAdd32Barrier.restype = ctypes.c_int32

    def _ATOMIC_ADD(addr, delta):  # noqa: N802
        _libc.OSAtomicAdd32Barrier(delta, addr)
        return True


def _add(word, delta):
    """Adds `delta` to a shared u32, atomically where the OS offers it."""
    if _ATOMIC_ADD is None or not _ATOMIC_ADD(ctypes.addressof(word), delta):
        word.value = (word.value + delta) & 0xFFFFFFFF


# Early wake-ups in a row (a wait that ended before its slice with nothing
# to do) after which a waiter sleeps a short while: anyone on the topic can
# bump the words we wait on, and must not make us spin.
_EARLY_LIMIT = 8
_EARLY_SLEEP = 0.005


def _note_early(count, early_and_idle):
    if not early_and_idle:
        return 0
    count += 1
    if count >= _EARLY_LIMIT:
        time.sleep(_EARLY_SLEEP)
    return count


# Plain Python stores to the ring are not ordered on weakly ordered CPUs
# (ARM); an atomic read-modify-write through the OS is a full barrier there.
# x86 keeps stores and loads in order, so no fence is needed.
_STRONG_ORDER = platform.machine().lower() in ("x86_64", "amd64", "i386", "i686", "x86")
_fence_word = ctypes.c_uint32(0)


def _fence():
    if not _STRONG_ORDER and _ATOMIC_ADD is not None:
        _ATOMIC_ADD(ctypes.addressof(_fence_word), 0)


def _str(s):
    b = s.encode()
    return struct.pack("<H", len(b)) + b


class _Reader:
    def __init__(self, data):
        self.d, self.i = data, 0

    def take(self, fmt):
        v = struct.unpack_from(fmt, self.d, self.i)
        self.i += struct.calcsize(fmt)
        return v[0]

    def str(self):
        n = self.take("<H")
        s = self.d[self.i : self.i + n].decode()
        self.i += n
        return s


def _close(fd):
    if _WINDOWS:
        _k32.CloseHandle(fd)
    else:
        os.close(fd)


def _map_view(handle, length, writable):
    """Maps a section handle; a ctypes byte array over the view."""
    addr = _k32.MapViewOfFile(handle, _FILE_MAP_WRITE if writable else _FILE_MAP_READ, 0, 0, length)
    if not addr:
        raise ctypes.WinError(ctypes.get_last_error())
    return (ctypes.c_char * length).from_address(addr)


class Topic:
    """One end of a topic. Use `send` on publishers, `recv` on subscribers."""

    def __init__(self, fds, record_size, capacity, ring_len, signal_len, writable,
                 lossless=False, cursor=NO_CURSOR, pages=()):
        self.record_size, self.capacity = record_size, capacity
        self.stride = (16 + record_size + 63) // 64 * 64
        self.lossless = lossless
        self.cursor = cursor if lossless and not writable else NO_CURSOR
        if (record_size == 0 or capacity == 0 or signal_len < 64 or ring_len < HEADER + capacity * self.stride
                or (lossless and signal_len < SIGNAL_LEN_LOSSLESS)
                or (self.cursor != NO_CURSOR and len(pages) != 1)
                or len(pages) > MAX_CURSORS):
            for f in list(fds) + list(pages):
                _close(f)
            raise Error(1, "bad topic parameters")
        # Cursor pages (protocol 5): a lossless publisher reads every
        # reader's (read-only), a reader with a cursor writes its own.
        self._pages = []
        use = lossless and (writable or self.cursor != NO_CURSOR)
        for f in pages:
            if use:
                if _WINDOWS:
                    self._pages.append(_map_view(f, CURSOR_PAGE, not writable))
                else:
                    prot = mmap.PROT_READ | (0 if writable else mmap.PROT_WRITE)
                    self._pages.append(mmap.mmap(f, CURSOR_PAGE, mmap.MAP_SHARED, prot))
            _close(f)
        self._event = self._release_event = None
        if _WINDOWS:
            self.ring = _map_view(fds[0], ring_len, writable)
            self.signal = _map_view(fds[1], signal_len, True)
            self._event, self._release_event = fds[2], fds[3]
        else:
            prot = mmap.PROT_READ | (mmap.PROT_WRITE if writable else 0)
            self.ring = mmap.mmap(fds[0], ring_len, mmap.MAP_SHARED, prot)
            self.signal = mmap.mmap(fds[1], signal_len, mmap.MAP_SHARED, mmap.PROT_READ | mmap.PROT_WRITE)
        _close(fds[0])
        _close(fds[1])
        u32 = lambda off: ctypes.c_uint32.from_buffer(self.signal, off)  # noqa: E731
        self._notify, self._waiters = u32(0), u32(4)
        self._release, self._pwait, self._joins = u32(8), u32(12), u32(16)
        self._notify_addr = ctypes.addressof(self._notify)
        self._release_addr = ctypes.addressof(self._release)
        self._limit, self._joins_seen = 0, 0
        self._writable = writable
        self._ring_view = None  # memoryview over the ring, made on first loan/borrow
        self._lent = None  # (offset, length, seq or stamp) of the lent slot
        self.next = self._write_seq()
        self.lost = 0
        if self.cursor != NO_CURSOR:
            # Hold the publisher back at a lower bound, announce the join (it
            # rescans cursors), then start at the newest record.
            self._mine = ctypes.c_uint64.from_buffer(self._pages[0], 0)
            self._mine.value = self.next + 1
            self._joins.value = (self._joins.value + 1) & 0xFFFFFFFF
            self.next = self._write_seq()
            self._mine.value = self.next + 1
            self._bump_release()

    def _write_seq(self):
        return struct.unpack_from("<Q", self.ring, OFF_WRITE_SEQ)[0]

    def _slot(self, seq):
        return HEADER + (seq % self.capacity) * self.stride

    def _bump_release(self):
        self._release.value = (self._release.value + 1) & 0xFFFFFFFF
        if self._release_event is not None:
            _k32.SetEvent(self._release_event)
        else:
            _futex(self._release_addr, _FUTEX_WAKE, 0x7FFFFFFF)

    def _moved(self):
        """Lossless subscriber: announce progress, wake a waiting publisher."""
        if self.cursor != NO_CURSOR:
            self._mine.value = self.next + 1
            if self._pwait.value:
                self._bump_release()

    def _scan(self, seq):
        """How far the publisher may write: the lowest next sequence number
        of all active readers, never above `seq`, plus capacity. Starting at
        `seq` keeps a forged `joins` word harmless: a reader that joins
        after this scan starts at `seq` or later."""
        low = seq
        for page in self._pages:
            c = struct.unpack_from("<Q", page, 0)[0]
            if c and c - 1 < low:
                low = c - 1
        return low + self.capacity

    def _wait_room(self, seq, timeout):
        joins = self._joins.value
        if joins == self._joins_seen and seq < self._limit:
            return
        self._joins_seen = joins
        end = None if timeout is None else time.monotonic() + timeout
        early = 0
        while True:
            self._limit = self._scan(seq)
            if seq < self._limit:
                return
            left = 0.1
            if end is not None:
                left = min(left, end - time.monotonic())
                if left <= 0:
                    raise TimeoutError("subscribers did not keep up")
            self._pwait.value += 1
            seen = self._release.value
            if seq >= self._scan(seq):
                start = time.monotonic()
                self._wait_word(self._release_addr, self._release, self._release_event, seen, left)
                early = _note_early(early, time.monotonic() - start < left and seq >= self._scan(seq))
            self._pwait.value = max(self._pwait.value - 1, 0)
            self._joins_seen = self._joins.value

    def send(self, data, timeout=None):
        """Publishes `data` (at most record_size bytes). On a lossless topic
        waits for the slowest reader: up to `timeout` seconds (None: as long
        as it takes), then TimeoutError and nothing is written."""
        self.send_parts((data,), timeout)

    def send_parts(self, parts, timeout=None):
        """Publishes one record made of the bytes-like `parts`, written into
        the slot one after another (no joined copy); otherwise as `send`."""
        parts = [memoryview(p).cast("B") for p in parts]
        total = sum(len(p) for p in parts)
        seq, off = self._begin(total, timeout)
        at = off + 16
        for p in parts:
            self.ring[at : at + len(p)] = p
            at += len(p)
        self._commit(seq, off, total)

    def loan(self, n, timeout=None):
        """Lends the next ring slot for a record of `n` bytes, to be written
        in place: `with topic.loan(n) as mv: mv[:] = ...`. The record is
        published when the block ends, and not at all if it raises (the
        slot's old record then counts as overwritten). `mv` is a writable
        memoryview (numpy.frombuffer works on it) holding stale bytes of an
        older record; it is released when the block ends. Waits for room
        like `send`."""
        return _Loan(self, n, timeout)

    def borrow(self, timeout=None):
        """Lends the next record in place, without a copy: `with
        topic.borrow(timeout) as mv:` gives a read-only memoryview, or None
        if nothing arrived within `timeout` seconds (None: wait as long as
        it takes). The view is released when the block ends and the reader
        moves on; on a lossless topic the publisher cannot overwrite the
        record before that, on a lossy one it can: `topic.intact()` says
        whether it did. The bytes live in shared memory a hostile publisher
        can write at any time: copy what you validate before relying on it."""
        return _Borrow(self, timeout)

    def intact(self):
        """While a record is borrowed: whether the publisher has not started
        overwriting it. Check it after reading."""
        if self._lent is None:
            raise ValueError("no record is borrowed")
        off, _, expect = self._lent
        _fence()
        return struct.unpack_from("<Q", self.ring, off)[0] == expect

    def _begin(self, n, timeout):
        if n > self.record_size:
            raise ValueError(f"record of {n} bytes exceeds {self.record_size}")
        seq = self._write_seq()
        if self.lossless:
            self._wait_room(seq, timeout)
        off = self._slot(seq)
        struct.pack_into("<Q", self.ring, off, 2 * seq + 1)
        _fence()
        return seq, off

    def _commit(self, seq, off, n):
        struct.pack_into("<I", self.ring, off + 8, n)
        _fence()
        struct.pack_into("<Q", self.ring, off, 2 * seq + 2)
        _fence()
        struct.pack_into("<Q", self.ring, OFF_WRITE_SEQ, seq + 1)
        self._notify.value = (self._notify.value + 1) & 0xFFFFFFFF
        if self._waiters.value:
            if self._event is not None:
                _k32.SetEvent(self._event)
            else:
                _futex(self._notify_addr, _FUTEX_WAKE, 0x7FFFFFFF)

    def _view(self, off, n, writable):
        """A memoryview of n ring bytes at off (no copy)."""
        if self._ring_view is None:
            if _WINDOWS:
                # A ctypes array's buffer format ("<c") cannot be cast to
                # bytes; a view straight over the mapped memory can.
                make = ctypes.pythonapi.PyMemoryView_FromMemory
                make.restype = ctypes.py_object
                make.argtypes = (ctypes.c_void_p, ctypes.c_ssize_t, ctypes.c_int)
                flag = 0x200 if self._writable else 0x100  # PyBUF_WRITE / PyBUF_READ
                v = make(ctypes.addressof(self.ring), len(self.ring), flag)
            else:
                v = memoryview(self.ring).cast("B")
            # A subscriber's ring is mapped read-only: writing would crash.
            self._ring_view = v if self._writable else v.toreadonly()
        mv = self._ring_view[off : off + n]
        return mv if writable else mv.toreadonly()

    def _wait_word(self, addr, word, event, seen, timeout):
        if event is None:
            _futex(addr, _FUTEX_WAIT, seen, timeout)
            return
        # Reset, re-check, then a short slice (two waiters may reset each
        # other's wake-up).
        _k32.ResetEvent(event)
        if word.value != seen:
            return
        _k32.WaitForSingleObject(event, max(1, min(int(timeout * 1000), _WAIT_SLICE_MS)))

    def _wait(self, seen, timeout):
        self._wait_word(self._notify_addr, self._notify, self._event, seen, timeout)

    def _next(self):
        """The next complete record as (offset, length, stamp), skipping and
        counting overwritten ones; None if there is nothing new."""
        while True:
            w = self._write_seq()
            if self.next >= w:
                return None
            _fence()
            if w - self.next > self.capacity:
                self.lost += w - self.capacity - self.next
                self.next = w - self.capacity
            off = self._slot(self.next)
            expect = 2 * self.next + 2
            if struct.unpack_from("<Q", self.ring, off)[0] != expect:
                self._advance(False)
                continue
            _fence()
            n = min(struct.unpack_from("<I", self.ring, off + 8)[0], self.record_size)
            return off, n, expect

    def _advance(self, intact):
        """Moves past the current record, counting it lost unless intact."""
        if not intact:
            self.lost += 1
        self.next += 1
        self._moved()

    def try_recv(self):
        """The next record as bytes, or None if there is nothing new."""
        while True:
            found = self._next()
            if found is None:
                return None
            off, n, expect = found
            data = self.ring[off + 16 : off + 16 + n]
            _fence()
            ok = struct.unpack_from("<Q", self.ring, off)[0] == expect
            self._advance(ok)
            if ok:
                return data

    def close(self):
        """Frees a lossless reader's slot (the runtime also does on exit)."""
        if self.cursor != NO_CURSOR:
            self._mine.value = 0
            self.cursor = NO_CURSOR
            self._bump_release()

    def recv(self, timeout=None):
        """Waits for the next record; None after `timeout` seconds."""
        return self._await(self.try_recv, timeout)

    def _await(self, attempt, timeout):
        """Calls `attempt` until it returns something, sleeping on the notify
        word in between; None after `timeout` seconds."""
        end = None if timeout is None else time.monotonic() + timeout
        early = 0
        while True:
            seen = self._notify.value
            data = attempt()
            if data is not None:
                return data
            left = POLL_FALLBACK if end is None else min(end - time.monotonic(), POLL_FALLBACK)
            if end is not None and end - time.monotonic() <= 0:
                return None
            _add(self._waiters, 1)
            if self._write_seq() <= self.next:
                start = time.monotonic()
                self._wait(seen, max(left, 0))
                early = _note_early(early, time.monotonic() - start < left and self._write_seq() <= self.next)
            _add(self._waiters, -1)




class _Loan:
    """`Topic.loan` context: a writable view of the slot, published on a
    clean exit."""

    def __init__(self, topic, n, timeout):
        self._t, self._n, self._timeout = topic, n, timeout
        self._mv = None

    def __enter__(self):
        t = self._t
        if t._lent is not None:
            raise ValueError("a slot is already lent")
        self._seq, self._off = t._begin(self._n, self._timeout)
        t._lent = (self._off, self._n, self._seq)
        self._mv = t._view(self._off + 16, self._n, True)
        return self._mv

    def __exit__(self, exc_type, exc, tb):
        t = self._t
        self._mv.release()
        t._lent = None
        if exc_type is None:
            t._commit(self._seq, self._off, self._n)
        return False


class _Borrow:
    """`Topic.borrow` context: a read-only view of the next record; the
    reader moves past it on exit."""

    def __init__(self, topic, timeout):
        self._t, self._timeout = topic, timeout
        self._mv = None

    def __enter__(self):
        t = self._t
        if t._lent is not None:
            raise ValueError("a record is already borrowed")
        found = t._await(t._next, self._timeout)
        if found is None:
            return None
        t._lent = found
        off, n, _ = found
        self._mv = t._view(off + 16, n, False)
        return self._mv

    def __exit__(self, exc_type, exc, tb):
        t = self._t
        if self._mv is None:
            return False
        self._mv.release()
        ok = t.intact()
        t._lent = None
        t._advance(ok)
        return False


class Client:
    """Connection to the runtime (from SERVESLOT_CONTROL_FD)."""

    def __init__(self, fd=None):
        fd = int(os.environ["SERVESLOT_CONTROL_FD"]) if fd is None else fd
        if _WINDOWS:
            self.sock, self._pipe, self._stream = None, fd, True
        else:
            self.sock, self._pipe = socket.socket(fileno=fd), None
            # Linux: SOCK_SEQPACKET (one message per recv); macOS: a stream.
            self._stream = self.sock.type == socket.SOCK_STREAM
        self._send(struct.pack("<BI", HELLO, PROTOCOL_VERSION))
        tag, r, _ = self._recv()
        if tag != WELCOME:
            raise Error(1, f"expected Welcome, got {tag}")
        r.take("<I")
        self.name = r.str()
        self.devices = []  # (kind, backend, name, items, fd)
        for _ in range(r.take("<H")):
            tag, r, fds = self._recv()
            if tag != DEVICE or len(fds) != 1:
                raise Error(1, "bad Device message")
            kind, backend, name = r.take("<B"), r.take("<B"), r.str()
            items = [r.take("<I") for _ in range(r.take("<H"))]
            self.devices.append([kind, backend, name, items, fds[0]])

    def _send(self, body):
        frame = struct.pack("<I", len(body)) + body
        if self._pipe is None:
            self.sock.sendall(frame)
            return
        frame += b"\0"  # no handles from the plugin
        done = _wt.DWORD()
        while frame:
            if not _k32.WriteFile(self._pipe, frame, len(frame), ctypes.byref(done), None) or not done.value:
                raise Error(1, "runtime closed the control pipe")
            frame = frame[done.value :]

    def _read_pipe(self, n):
        buf = ctypes.create_string_buffer(max(n, 1))
        got, done = 0, _wt.DWORD()
        while got < n:
            ptr = ctypes.byref(buf, got)
            if not _k32.ReadFile(self._pipe, ptr, n - got, ctypes.byref(done), None) or not done.value:
                raise Error(1, "runtime closed the control pipe")
            got += done.value
        return buf.raw[:n]

    def _recv_pipe(self):
        """Length prefix, body, then a count byte and that many u64 handles."""
        head = self._read_pipe(4)
        body = struct.unpack("<I", head)[0]
        if body > MAX_FRAME - 4:
            raise Error(1, "frame too large")
        data = head + self._read_pipe(body)
        count = self._read_pipe(1)[0]
        fds = [struct.unpack("<Q", self._read_pipe(8))[0] for _ in range(count)]
        return data, fds

    def _recv_stream(self):
        """Length prefix first (fds come with the first bytes), then the body."""
        data, fds = b"", []
        want = 4
        while len(data) < want:
            chunk, got, _flags, _addr = socket.recv_fds(self.sock, want - len(data), MAX_FDS)
            if not chunk:
                raise Error(1, "runtime closed the control socket")
            for f in got:
                os.set_inheritable(f, False)
            data += chunk
            fds += got
            if len(data) == 4 and want == 4:
                want = 4 + struct.unpack("<I", data)[0]
                if want > MAX_FRAME:
                    raise Error(1, "frame too large")
        return data, fds

    def _recv(self):
        if self._pipe is not None:
            data, fds = self._recv_pipe()
        elif self._stream:
            data, fds = self._recv_stream()
        else:
            data, fds, _flags, _addr = socket.recv_fds(self.sock, MAX_FRAME, MAX_FDS)
        if not data:
            raise Error(1, "runtime closed the control socket")
        r = _Reader(data)
        if r.take("<I") != len(data) - 4:
            raise Error(1, "bad length prefix")
        tag = r.take("<B")
        if tag == ERROR:
            code = r.take("<H")
            for f in fds:
                _close(f)
            raise Error(code, r.str())
        return tag, r, fds

    def device_fd(self, kind, name):
        """Takes the fd of a declared device (once)."""
        for d in self.devices:
            if d[0] == KINDS[kind] and d[2] == name:
                if d[4] < 0:
                    raise Error(0, f"{name} already taken")
                fd, d[4] = d[4], -1
                return fd
        raise Error(3, f"{kind} {name} is not declared in the manifest")

    def _open(self, kind, topic):
        self._send(struct.pack("<BB", OPEN, kind) + _str(topic))
        tag, r, fds = self._recv()
        # Ring and signal page; on Windows also the notify and release
        # events; then any cursor pages.
        base = 4 if _WINDOWS else 2
        if tag != GRANTED or len(fds) < base:
            for f in fds:
                _close(f)
            raise Error(1, "bad Granted message")
        r.take("<B")
        r.str()
        rs, cap, rl, sl = r.take("<I"), r.take("<I"), r.take("<Q"), r.take("<Q")
        lossless, cursor = False, NO_CURSOR
        if len(r.d) - r.i >= 8:  # protocol 4 flow fields
            lossless, cursor = bool(r.take("<I") & 1), r.take("<I")
        return Topic(fds[:base], rs, cap, rl, sl, kind == 0, lossless, cursor, fds[base:])

    def publish(self, topic):
        return self._open(0, topic)

    def subscribe(self, topic):
        return self._open(1, topic)

    def connect(self, addr):
        """A TCP socket to a peer listed under needs.connect."""
        if _WINDOWS:
            raise Error(1, "brokered connections are not supported on Windows yet")
        self._send(struct.pack("<B", CONNECT) + _str(addr))
        tag, _r, fds = self._recv()
        if tag != CONNECTED or len(fds) != 1:
            raise Error(1, "bad Connected message")
        return socket.socket(fileno=fds[0])
