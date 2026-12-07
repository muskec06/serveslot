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

__version__ = "0.1.0"  # Serveslot version (docs/VERSIONING.md)
PROTOCOL_VERSION = 3
MAX_FRAME = 4096
HEADER = 128
OFF_WRITE_SEQ = 64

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

    def __init__(self, fds, record_size, capacity, ring_len, signal_len, writable):
        self.record_size, self.capacity = record_size, capacity
        self.stride = (16 + record_size + 63) // 64 * 64
        if record_size == 0 or capacity == 0 or signal_len < 64 or ring_len < HEADER + capacity * self.stride:
            for f in fds:
                _close(f)
            raise Error(1, "bad topic parameters")
        self._event = None
        if _WINDOWS:
            self.ring = _map_view(fds[0], ring_len, writable)
            self.signal = _map_view(fds[1], signal_len, True)
            self._event = fds[2]
            _close(fds[3])  # release event: lossless cursors, not used here
        else:
            prot = mmap.PROT_READ | (mmap.PROT_WRITE if writable else 0)
            self.ring = mmap.mmap(fds[0], ring_len, mmap.MAP_SHARED, prot)
            self.signal = mmap.mmap(fds[1], signal_len, mmap.MAP_SHARED, mmap.PROT_READ | mmap.PROT_WRITE)
        _close(fds[0])
        _close(fds[1])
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
            if self._event is not None:
                _k32.SetEvent(self._event)
            else:
                _futex(self._notify_addr, _FUTEX_WAKE, 0x7FFFFFFF)

    def _wait(self, seen, timeout):
        if self._event is None:
            _futex(self._notify_addr, _FUTEX_WAIT, seen, timeout)
            return
        # Reset, re-check, then a short slice (two waiters may reset each
        # other's wake-up).
        _k32.ResetEvent(self._event)
        if self._notify.value != seen:
            return
        _k32.WaitForSingleObject(self._event, max(1, min(int(timeout * 1000), _WAIT_SLICE_MS)))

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
                self._wait(seen, max(left, 0))
            self._waiters.value = max(self._waiters.value - 1, 0)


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
        if self._pipe is not None:
            data, fds = self._recv_pipe()
        elif self._stream:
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
        # Ring and signal page; on Windows also the notify and release events.
        if tag != GRANTED or len(fds) != (4 if _WINDOWS else 2):
            for f in fds:
                _close(f)
            raise Error(1, "bad Granted message")
        r.take("<B")
        r.str()
        rs, cap, rl, sl = r.take("<I"), r.take("<I"), r.take("<Q"), r.take("<Q")
        return Topic(fds, rs, cap, rl, sl, kind == 0)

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
