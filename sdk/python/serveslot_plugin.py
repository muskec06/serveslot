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

Python has no atomic read-modify-write on shared memory, so a Python
subscriber counts itself in the shared waiter counter non-atomically; a
lost update only costs extra wake-ups or a wake-up delayed until the
fallback poll interval, never data.
"""

import ctypes
import mmap
import os
import platform
import socket
import struct
import time

PROTOCOL_VERSION = 3
MAX_FRAME = 4096
HEADER = 128
OFF_WRITE_SEQ = 64

HELLO, WELCOME, OPEN, GRANTED, ERROR, DEVICE, CONNECT, CONNECTED = 1, 2, 3, 4, 5, 6, 7, 8
KINDS = {"serial": 0, "i2c": 1, "gpio": 2}

_DARWIN = platform.system() == "Darwin"
_FUTEX = None if _DARWIN else {
    "x86_64": 202, "aarch64": 98, "armv7l": 240, "armv6l": 240, "i686": 240
}.get(platform.machine())
_FUTEX_WAIT, _FUTEX_WAKE = 0, 1
_libc = ctypes.CDLL(None, use_errno=True)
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


class Topic:
    """One end of a topic. Use `send` on publishers, `recv` on subscribers."""

    def __init__(self, ring_fd, signal_fd, record_size, capacity, ring_len, signal_len, writable):
        self.record_size, self.capacity = record_size, capacity
        self.stride = (16 + record_size + 63) // 64 * 64
        if record_size == 0 or capacity == 0 or signal_len < 64 or ring_len < HEADER + capacity * self.stride:
            raise Error(1, "bad topic parameters")
        prot = mmap.PROT_READ | (mmap.PROT_WRITE if writable else 0)
        self.ring = mmap.mmap(ring_fd, ring_len, mmap.MAP_SHARED, prot)
        self.signal = mmap.mmap(signal_fd, signal_len, mmap.MAP_SHARED, mmap.PROT_READ | mmap.PROT_WRITE)
        os.close(ring_fd)
        os.close(signal_fd)
        self._notify = ctypes.c_uint32.from_buffer(self.signal, 0)
        self._waiters = ctypes.c_uint32.from_buffer(self.signal, 4)
        self._notify_addr = ctypes.addressof(self._notify)
        self.next = self._write_seq()
        self.lost = 0

    def _write_seq(self):
        return struct.unpack_from("<Q", self.ring, OFF_WRITE_SEQ)[0]

    def _slot(self, seq):
        return HEADER + (seq % self.capacity) * self.stride

    def send(self, data):
        """Publishes `data` (at most record_size bytes)."""
        if len(data) > self.record_size:
            raise ValueError(f"record of {len(data)} bytes exceeds {self.record_size}")
        seq = self._write_seq()
        off = self._slot(seq)
        struct.pack_into("<Q", self.ring, off, 2 * seq + 1)
        struct.pack_into("<I", self.ring, off + 8, len(data))
        self.ring[off + 16 : off + 16 + len(data)] = data
        struct.pack_into("<Q", self.ring, off, 2 * seq + 2)
        struct.pack_into("<Q", self.ring, OFF_WRITE_SEQ, seq + 1)
        self._notify.value = (self._notify.value + 1) & 0xFFFFFFFF
        if self._waiters.value:
            _futex(self._notify_addr, _FUTEX_WAKE, 0x7FFFFFFF)

    def try_recv(self):
        """The next record as bytes, or None if there is nothing new."""
        while True:
            w = self._write_seq()
            if self.next >= w:
                return None
            if w - self.next > self.capacity:
                self.lost += w - self.capacity - self.next
                self.next = w - self.capacity
            off = self._slot(self.next)
            expect = 2 * self.next + 2
            if struct.unpack_from("<Q", self.ring, off)[0] != expect:
                self.lost += 1
                self.next += 1
                continue
            n = min(struct.unpack_from("<I", self.ring, off + 8)[0], self.record_size)
            data = self.ring[off + 16 : off + 16 + n]
            if struct.unpack_from("<Q", self.ring, off)[0] != expect:
                self.lost += 1
                self.next += 1
                continue
            self.next += 1
            return data

    def recv(self, timeout=None):
        """Waits for the next record; None after `timeout` seconds."""
        end = None if timeout is None else time.monotonic() + timeout
        while True:
            seen = self._notify.value
            data = self.try_recv()
            if data is not None:
                return data
            left = POLL_FALLBACK if end is None else min(end - time.monotonic(), POLL_FALLBACK)
            if end is not None and end - time.monotonic() <= 0:
                return None
            self._waiters.value += 1
            if self._write_seq() <= self.next:
                _futex(self._notify_addr, _FUTEX_WAIT, seen, max(left, 0))
            self._waiters.value = max(self._waiters.value - 1, 0)


class Client:
    """Connection to the runtime (from SERVESLOT_CONTROL_FD)."""

    def __init__(self, fd=None):
        fd = int(os.environ["SERVESLOT_CONTROL_FD"]) if fd is None else fd
        self.sock = socket.socket(fileno=fd)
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
        self.sock.sendall(struct.pack("<I", len(body)) + body)

    def _recv_stream(self):
        """Length prefix first (fds come with the first bytes), then the body."""
        data, fds = b"", []
        want = 4
        while len(data) < want:
            chunk, got, _flags, _addr = socket.recv_fds(self.sock, want - len(data), 4)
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
        if self._stream:
            data, fds = self._recv_stream()
        else:
            data, fds, _flags, _addr = socket.recv_fds(self.sock, MAX_FRAME, 4)
        if not data:
            raise Error(1, "runtime closed the control socket")
        r = _Reader(data)
        if r.take("<I") != len(data) - 4:
            raise Error(1, "bad length prefix")
        tag = r.take("<B")
        if tag == ERROR:
            code = r.take("<H")
            for f in fds:
                os.close(f)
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
        if tag != GRANTED or len(fds) != 2:
            raise Error(1, "bad Granted message")
        r.take("<B")
        r.str()
        rs, cap, rl, sl = r.take("<I"), r.take("<I"), r.take("<Q"), r.take("<Q")
        return Topic(fds[0], fds[1], rs, cap, rl, sl, kind == 0)

    def publish(self, topic):
        return self._open(0, topic)

    def subscribe(self, topic):
        return self._open(1, topic)

    def connect(self, addr):
        """A TCP socket to a peer listed under needs.connect."""
        self._send(struct.pack("<B", CONNECT) + _str(addr))
        tag, _r, fds = self._recv()
        if tag != CONNECTED or len(fds) != 1:
            raise Error(1, "bad Connected message")
        return socket.socket(fileno=fds[0])
