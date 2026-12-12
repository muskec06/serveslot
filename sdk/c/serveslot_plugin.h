/* SPDX-License-Identifier: AGPL-3.0-only
 * Copyright (C) 2026 muskec06 (https://github.com/muskec06/serveslot) */
/*
 * serveslot_plugin.h - single-header C client for Serveslot plugins (protocol 4).
 *
 * In exactly one .c file:   #define _GNU_SOURCE   (before any #include)
 *                           #define SERVESLOT_IMPLEMENTATION
 *                           #include "serveslot_plugin.h"
 * Linux, macOS and Windows; needs GCC/Clang __atomic builtins (on Windows
 * build with clang or clang-cl, MinGW gcc also works; cl.exe has no
 * __atomic). No allocation after ssp_init. See docs/PROTOCOL.md for the
 * wire format.
 *
 *   ssp_client c;
 *   if (ssp_init(&c) != 0) ...             // handshake, receives devices
 *   ssp_topic t;
 *   ssp_subscribe(&c, "sensor/raw", &t);   // or ssp_publish(...)
 *   unsigned char buf[64];
 *   int n = ssp_recv(&t, buf, sizeof buf, -1);   // wait forever
 *   int fd = ssp_device_fd(&c, SSP_SERIAL, "/dev/ttyS1");
 *   int sock = ssp_connect(&c, "broker:1883");
 *
 * Functions return 0 / a non-negative value on success and -1 on error
 * with errno set (EACCES: not in the manifest, ENOENT: unknown topic,
 * ECONNREFUSED: peer unreachable, EPROTO: protocol error).
 * On Windows device and socket "fds" are HANDLE values (ssp_handle).
 */
#ifndef SERVESLOT_H
#define SERVESLOT_H

#include <stddef.h>
#include <stdint.h>

/* Serveslot version this header belongs to (docs/VERSIONING.md). */
#define SSP_VERSION "0.1.0"
#define SSP_PROTOCOL_VERSION 5
/* Lossless subscribers per topic (each has its own cursor page). */
#define SSP_MAX_CURSORS 64
#define SSP_MAX_DEVICES 16
#define SSP_NAME_MAX 128

/* A file descriptor on Unix, a HANDLE value on Windows. */
#ifdef _WIN32
typedef intptr_t ssp_handle;
#else
typedef int ssp_handle;
#endif

enum ssp_device_kind { SSP_SERIAL = 0, SSP_I2C = 1, SSP_GPIO = 2 };

typedef struct {
    int kind;
    int backend; /* 0 kernel, 1 in-memory fake */
    char name[SSP_NAME_MAX];
    ssp_handle fd; /* -1 once taken */
} ssp_device;

typedef struct {
    ssp_handle sock;
    char name[SSP_NAME_MAX];
    int ndevices;
    ssp_device devices[SSP_MAX_DEVICES];
} ssp_client;

typedef struct {
    uint32_t record_size, capacity;
    size_t ring_len, signal_len;
    unsigned char *ring;
    unsigned char *signal;
    uint64_t next; /* subscriber: next sequence number */
    uint64_t lost; /* subscriber: records overwritten before read */
    int lossless;    /* the publisher waits for the slowest reader */
    uint32_t cursor; /* subscriber's cursor slot, or SSP__NO_CURSOR */
    uint64_t limit;  /* publisher: sequence numbers below are free to write */
    uint32_t joins_seen;
    uint64_t slice_ns; /* subscriber: longest sleep without a wake-up (0 = minimum) */
    /* Lossless cursor pages (protocol 5): a publisher maps every reader's
     * read-only, a subscriber with a cursor only its own, writable. */
    unsigned char *cursors[SSP_MAX_CURSORS];
    uint32_t ncursors;
    /* The slot lent by ssp_send_begin / ssp_recv_begin (NULL if none), its
     * record length and sequence number (publisher) or stamp (subscriber). */
    unsigned char *lent;
    size_t lent_len;
    uint64_t lent_at;
#ifdef _WIN32
    void *notify_event;  /* wakes waiters on the notify word */
    void *release_event; /* wakes a lossless publisher waiting for room */
#endif
} ssp_topic;

int ssp_init(ssp_client *c);
/* Takes ownership of a device fd declared in the manifest (once). */
ssp_handle ssp_device_fd(ssp_client *c, int kind, const char *name);
int ssp_publish(ssp_client *c, const char *topic, ssp_topic *t);
int ssp_subscribe(ssp_client *c, const char *topic, ssp_topic *t);
/* Publishes len <= record_size bytes; returns 0. On a lossless topic it
 * first waits until every reader has read the slot it overwrites. */
int ssp_send(ssp_topic *t, const void *data, size_t len);
/* Like ssp_send, waiting at most timeout_ms (-1 = forever) for room on a
 * lossless topic; -1 with errno EAGAIN when it stays full (nothing sent). */
int ssp_send_timeout(ssp_topic *t, const void *data, size_t len, int timeout_ms);
/* Copies the next record (truncated to cap) and returns its length;
 * waits up to timeout_ms (-1 = forever); returns -1 with errno EAGAIN on
 * timeout. */
int ssp_recv(ssp_topic *t, void *buf, size_t cap, int timeout_ms);
/* Zero-copy publishing: lends the next ring slot for a record of len <=
 * record_size bytes; *ptr points at len writable bytes holding stale data
 * of an older record. Waits like ssp_send_timeout on a lossless topic.
 * Publish with ssp_send_commit, or give up with ssp_send_abort (nothing is
 * published; the slot's old record counts as overwritten). One loan per
 * topic at a time; returns 0, or -1 with errno EMSGSIZE, EAGAIN (timeout)
 * or EBUSY (a loan is open). */
int ssp_send_begin(ssp_topic *t, size_t len, void **ptr, int timeout_ms);
/* Publishes the lent record; 0, or -1 with errno EINVAL if none is lent. */
int ssp_send_commit(ssp_topic *t);
void ssp_send_abort(ssp_topic *t);
/* Zero-copy reading: lends the next record in place (*ptr, *len), waiting
 * up to timeout_ms (-1 = forever); -1 with errno EAGAIN on timeout, EBUSY
 * if a record is already lent. The record stays lent until ssp_recv_end;
 * on a lossless topic the publisher cannot overwrite it until then, on a
 * lossy one it can. The bytes are shared memory a hostile publisher can
 * write at any time: copy what you validate before relying on it. */
int ssp_recv_begin(ssp_topic *t, const void **ptr, size_t *len, int timeout_ms);
/* Moves past the lent record: 1 if it was intact, 0 if the publisher
 * overwrote it while lent (counted in lost), -1 with errno EINVAL if none
 * is lent. */
int ssp_recv_end(ssp_topic *t);
/* TCP connection to a peer listed under needs.connect; returns the fd. */
ssp_handle ssp_connect(ssp_client *c, const char *addr);
void ssp_close(ssp_topic *t);

#ifdef SERVESLOT_IMPLEMENTATION

#include <errno.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>

#if defined(_MSC_VER) && !defined(__clang__)
#error "serveslot_plugin.h needs __atomic builtins: build with clang-cl or clang"
#endif

#define SSP__MAX_FRAME 4096
#define SSP__BUF (SSP__MAX_FRAME + 64) /* frame + Windows handle trailer */
#define SSP__HEADER 128
#define SSP__OFF_WRITE_SEQ 64

#define SSP__WSEQ(t) ((uint64_t *)((t)->ring + SSP__OFF_WRITE_SEQ))
#define SSP__NOTIFY(t) ((uint32_t *)((t)->signal))
#define SSP__WAITERS(t) ((uint32_t *)((t)->signal + 4))
#define SSP__RELEASE(t) ((uint32_t *)((t)->signal + 8))
#define SSP__PWAIT(t) ((uint32_t *)((t)->signal + 12))
#define SSP__JOINS(t) ((uint32_t *)((t)->signal + 16))
#define SSP__CURSOR(t, i) ((uint64_t *)((t)->cursors[i]))
#define SSP__OWN_CURSOR(t) SSP__CURSOR(t, 0)
#define SSP__CURSOR_PAGE 64u
#define SSP__SIGNAL_LOSSLESS 64u
/* Ring, signal page, two Windows events and the cursor pages. */
#define SSP__MAX_FDS (4 + SSP_MAX_CURSORS)
#define SSP__NO_CURSOR 0xffffffffu

/* Platform layer: control channel I/O (ssp__write, ssp__recv_raw), handle
 * closing, mapping, a monotonic clock, and wait/wake on the notify word.
 * Linux: a SOCK_SEQPACKET socket, fds as SCM_RIGHTS, futex.
 * macOS: a stream socket (fds arrive with the first bytes), __ulock.
 * Windows: a byte-mode named pipe; every message is followed by a count
 * byte and that many u64 handle values, already duplicated into this
 * process by the runtime; sections mapped with MapViewOfFile; a
 * manual-reset event per word (D-036). */
#ifdef _WIN32

#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>

#define SSP__CLOSE(h) CloseHandle((HANDLE)(h))

static uint64_t ssp__now_ns(void) {
    static LARGE_INTEGER freq;
    LARGE_INTEGER now;
    if (!freq.QuadPart) QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&now);
    return (uint64_t)((double)now.QuadPart * 1e9 / (double)freq.QuadPart);
}

static int ssp__write(ssp_handle sock, const unsigned char *p, size_t len) {
    while (len) {
        DWORD put = 0;
        if (!WriteFile((HANDLE)sock, p, (DWORD)len, &put, NULL) || put == 0) {
            errno = EPIPE; return -1;
        }
        p += put; len -= put;
    }
    return 0;
}

static int ssp__read_exact(ssp_handle sock, unsigned char *p, size_t len) {
    while (len) {
        DWORD got = 0;
        if (!ReadFile((HANDLE)sock, p, (DWORD)len, &got, NULL) || got == 0) {
            errno = EPIPE; return -1;
        }
        p += got; len -= got;
    }
    return 0;
}

/* Sends a frame plus an empty handle trailer (plugins send no handles). */
static int ssp__send_frame(ssp_handle sock, unsigned char *frame, size_t len) {
    frame[len] = 0;
    return ssp__write(sock, frame, len + 1);
}

/* Reads one message into buf (length prefix included) and its handles. */
static int ssp__recv_raw(ssp_handle sock, unsigned char *buf, size_t *n, ssp_handle *fds, int *nfds) {
    if (ssp__read_exact(sock, buf, 4) != 0) return -1;
    uint32_t body = (uint32_t)buf[0] | (uint32_t)buf[1] << 8 | (uint32_t)buf[2] << 16 | (uint32_t)buf[3] << 24;
    if (body > SSP__MAX_FRAME - 4) { errno = EPROTO; return -1; }
    unsigned char count;
    if (ssp__read_exact(sock, buf + 4, body) != 0 || ssp__read_exact(sock, &count, 1) != 0) return -1;
    for (int i = 0; i < count; i++) {
        unsigned char v[8];
        if (ssp__read_exact(sock, v, 8) != 0) return -1;
        uint64_t h = 0;
        for (int k = 7; k >= 0; k--) h = (h << 8) | v[k];
        if (*nfds < SSP__MAX_FDS) fds[(*nfds)++] = (ssp_handle)h; else CloseHandle((HANDLE)(uintptr_t)h);
    }
    *n = 4 + body;
    return 0;
}

static unsigned char *ssp__map(ssp_handle h, size_t len, int writable) {
    void *p = MapViewOfFile((HANDLE)h, writable ? FILE_MAP_WRITE : FILE_MAP_READ, 0, 0, len);
    if (!p) errno = ENOMEM;
    return (unsigned char *)p;
}
static void ssp__unmap(unsigned char *p, size_t len) { (void)len; UnmapViewOfFile(p); }

static void ssp__wait_on(uint32_t *word, void *ev, uint32_t seen, uint64_t left_ns) {
    /* Reset, re-check, then sleep at most 2 ms: two waiters may reset each
     * other's wake-up, the short slice bounds that (D-036). */
    ResetEvent((HANDLE)ev);
    if (__atomic_load_n(word, __ATOMIC_SEQ_CST) != seen) return;
    uint64_t ms = left_ns / 1000000u;
    WaitForSingleObject((HANDLE)ev, ms < 1 ? 1 : ms > 2 ? 2 : (DWORD)ms);
}
static void ssp__wake_on(uint32_t *word, void *ev) { (void)word; SetEvent((HANDLE)ev); }
#define SSP__NOTIFY_EV(t) ((t)->notify_event)
#define SSP__RELEASE_EV(t) ((t)->release_event)

#else /* Unix */

#include <fcntl.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#define SSP__CLOSE(fd) close(fd)

static uint64_t ssp__now_ns(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (uint64_t)ts.tv_sec * 1000000000u + (uint64_t)ts.tv_nsec;
}

#if defined(__linux__)
#include <linux/futex.h>
#include <sys/syscall.h>
#define SSP__STREAM 0
#define SSP__SEND_FLAGS MSG_NOSIGNAL
#define SSP__RECV_FLAGS MSG_CMSG_CLOEXEC
static void ssp__wait_on(uint32_t *word, void *ev, uint32_t seen, uint64_t left_ns) {
    (void)ev;
    struct timespec left = { (time_t)(left_ns / 1000000000u), (long)(left_ns % 1000000000u) };
    syscall(SYS_futex, word, FUTEX_WAIT, seen, &left, NULL, 0);
}
static void ssp__wake_on(uint32_t *word, void *ev) {
    (void)ev;
    syscall(SYS_futex, word, FUTEX_WAKE, INT_MAX, NULL, NULL, 0);
}
#elif defined(__APPLE__)
#define SSP__STREAM 1
#define SSP__SEND_FLAGS 0
#define SSP__RECV_FLAGS 0
extern int __ulock_wait(uint32_t op, void *addr, uint64_t value, uint32_t timeout_us);
extern int __ulock_wake(uint32_t op, void *addr, uint64_t wake_value);
#define SSP__UL_COMPARE_AND_WAIT_SHARED 3u
#define SSP__ULF_WAKE_ALL 0x100u
static void ssp__wait_on(uint32_t *word, void *ev, uint32_t seen, uint64_t left_ns) {
    (void)ev;
    uint64_t us = left_ns / 1000u;
    if (us == 0) us = 1; /* 0 would mean "no timeout" */
    if (us > UINT32_MAX) us = UINT32_MAX;
    __ulock_wait(SSP__UL_COMPARE_AND_WAIT_SHARED, word, seen, (uint32_t)us);
}
static void ssp__wake_on(uint32_t *word, void *ev) {
    (void)ev;
    __ulock_wake(SSP__UL_COMPARE_AND_WAIT_SHARED | SSP__ULF_WAKE_ALL, word, 0);
}
#else
#error "serveslot_plugin.h supports Linux, macOS and Windows"
#endif
#define SSP__NOTIFY_EV(t) NULL
#define SSP__RELEASE_EV(t) NULL

static int ssp__send_frame(ssp_handle sock, unsigned char *frame, size_t len) {
    size_t done = 0;
    while (done < len) {
        ssize_t r = send(sock, frame + done, len - done, SSP__SEND_FLAGS);
        if (r < 0 && errno == EINTR) continue;
        if (r <= 0) return -1;
        done += (size_t)r;
    }
    return 0;
}

/* One recvmsg: up to cap bytes, collecting fds (up to SSP__MAX_FDS). */
static ssize_t ssp__recvmsg(int sock, unsigned char *buf, size_t cap, int *fds, int *nfds) {
    char ctl[CMSG_SPACE(SSP__MAX_FDS * sizeof(int))];
    struct iovec iov = { buf, cap };
    struct msghdr m;
    memset(&m, 0, sizeof m);
    m.msg_iov = &iov; m.msg_iovlen = 1;
    m.msg_control = ctl; m.msg_controllen = sizeof ctl;
    ssize_t n;
    do n = recvmsg(sock, &m, SSP__RECV_FLAGS); while (n < 0 && errno == EINTR);
    if (n <= 0) { if (n == 0) errno = EPIPE; return -1; }
    for (struct cmsghdr *c = CMSG_FIRSTHDR(&m); c; c = CMSG_NXTHDR(&m, c)) {
        if (c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_RIGHTS) {
            int k = (int)((c->cmsg_len - CMSG_LEN(0)) / sizeof(int));
            for (int i = 0; i < k; i++) {
                int fd;
                memcpy(&fd, CMSG_DATA(c) + i * sizeof(int), sizeof(int));
                if (SSP__STREAM) fcntl(fd, F_SETFD, FD_CLOEXEC);
                if (*nfds < SSP__MAX_FDS) fds[(*nfds)++] = fd; else close(fd);
            }
        }
    }
    return n;
}

static int ssp__recv_raw(ssp_handle sock, unsigned char *buf, size_t *n, ssp_handle *fds, int *nfds) {
    if (!SSP__STREAM) {
        ssize_t k = ssp__recvmsg(sock, buf, SSP__MAX_FRAME, fds, nfds);
        if (k < 0) return -1;
        *n = (size_t)k;
        return 0;
    }
    size_t got = 0, want = 4;
    while (got < want) {
        ssize_t k = ssp__recvmsg(sock, buf + got, want - got, fds, nfds);
        if (k < 0) return -1;
        got += (size_t)k;
        if (got == 4 && want == 4) {
            uint32_t body = (uint32_t)buf[0] | (uint32_t)buf[1] << 8 | (uint32_t)buf[2] << 16 | (uint32_t)buf[3] << 24;
            if (body > SSP__MAX_FRAME - 4) { errno = EPROTO; return -1; }
            want = 4 + body;
        }
    }
    *n = got;
    return 0;
}

static unsigned char *ssp__map(ssp_handle fd, size_t len, int writable) {
    /* A mapping past the end of the file faults on first touch (SIGBUS). */
    struct stat st;
    if (fstat(fd, &st) != 0) return NULL;
    if (st.st_size < 0 || (uint64_t)st.st_size < len) { errno = EPROTO; return NULL; }
    void *p = mmap(NULL, len, writable ? PROT_READ | PROT_WRITE : PROT_READ, MAP_SHARED, fd, 0);
    return p == MAP_FAILED ? NULL : (unsigned char *)p;
}
static void ssp__unmap(unsigned char *p, size_t len) { munmap(p, len); }

#endif /* platform */

static void ssp__wait(ssp_topic *t, uint32_t seen, uint64_t left_ns) {
    ssp__wait_on(SSP__NOTIFY(t), SSP__NOTIFY_EV(t), seen, left_ns);
}
static void ssp__wake(ssp_topic *t) { ssp__wake_on(SSP__NOTIFY(t), SSP__NOTIFY_EV(t)); }

enum { SSP__HELLO = 1, SSP__WELCOME = 2, SSP__OPEN = 3, SSP__GRANTED = 4,
       SSP__ERROR = 5, SSP__DEVICE = 6, SSP__CONNECT = 7, SSP__CONNECTED = 8 };

/* Handles in a Granted reply: ring and signal page, plus on Windows the
 * notify and release events. */
#ifdef _WIN32
#define SSP__GRANTED_HANDLES 4
#else
#define SSP__GRANTED_HANDLES 2
#endif

typedef struct { const unsigned char *p; size_t n; int bad; } ssp__dec;

static uint32_t ssp__le(const unsigned char *p, int bytes) {
    uint32_t v = 0;
    for (int i = bytes - 1; i >= 0; i--) v = (v << 8) | p[i];
    return v;
}
static const unsigned char *ssp__take(ssp__dec *d, size_t n) {
    if (d->bad || d->n < n) { d->bad = 1; return NULL; }
    const unsigned char *p = d->p; d->p += n; d->n -= n; return p;
}
static uint32_t ssp__u(ssp__dec *d, int bytes) {
    const unsigned char *p = ssp__take(d, (size_t)bytes);
    return p ? ssp__le(p, bytes) : 0;
}
static uint64_t ssp__u64(ssp__dec *d) {
    uint64_t lo = ssp__u(d, 4); return lo | ((uint64_t)ssp__u(d, 4) << 32);
}
static void ssp__str(ssp__dec *d, char *out, size_t cap) {
    size_t n = ssp__u(d, 2);
    const unsigned char *p = ssp__take(d, n);
    if (!p) { if (cap) out[0] = 0; return; }
    if (n >= cap) n = cap - 1;
    memcpy(out, p, n); out[n] = 0;
}

/* Writes the length prefix into frame[0..4] and sends tag + payload. */
static int ssp__send(ssp_handle sock, unsigned char *frame, size_t len) {
    uint32_t rest = (uint32_t)(len - 4);
    for (int i = 0; i < 4; i++) frame[i] = (unsigned char)(rest >> (8 * i));
    return ssp__send_frame(sock, frame, len);
}
static size_t ssp__put_str(unsigned char *f, size_t at, const char *s) {
    size_t n = strlen(s);
    if (n > SSP__MAX_FRAME - at - 2) n = SSP__MAX_FRAME - at - 2;
    f[at] = (unsigned char)n; f[at + 1] = (unsigned char)(n >> 8);
    memcpy(f + at + 2, s, n);
    return at + 2 + n;
}

/* Receives one message; returns its tag and fills fds (up to SSP__MAX_FDS). */
static int ssp__recv(ssp_handle sock, unsigned char *buf, ssp__dec *d, ssp_handle *fds, int *nfds) {
    *nfds = 0;
    size_t n = 0;
    if (ssp__recv_raw(sock, buf, &n, fds, nfds) != 0) return -1;
    d->p = buf; d->n = n; d->bad = 0;
    if (n < 5 || ssp__u(d, 4) != (uint32_t)n - 4) { errno = EPROTO; return -1; }
    return (int)ssp__u(d, 1);
}

static void ssp__close_all(ssp_handle *fds, int nfds) {
    for (int i = 0; i < nfds; i++) SSP__CLOSE(fds[i]);
}

static int ssp__error(ssp__dec *d) {
    uint32_t code = ssp__u(d, 2);
    errno = code == 3 ? EACCES : code == 4 ? ENOENT : code == 6 ? ECONNREFUSED : EPROTO;
    return -1;
}

int ssp_init(ssp_client *c) {
    memset(c, 0, sizeof *c);
#ifdef _WIN32
    /* getenv is deprecated by the MSVC runtime. */
    char fd[32];
    DWORD got = GetEnvironmentVariableA("SERVESLOT_CONTROL_FD", fd, sizeof fd);
    if (got == 0 || got >= sizeof fd) { errno = ENOTCONN; return -1; }
#else
    const char *fd = getenv("SERVESLOT_CONTROL_FD");
    if (!fd) { errno = ENOTCONN; return -1; }
#endif
    c->sock = (ssp_handle)strtoll(fd, NULL, 10);
#ifdef SO_NOSIGPIPE
    { int one = 1; setsockopt(c->sock, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one); }
#endif
    unsigned char f[SSP__BUF];
    f[4] = SSP__HELLO;
    for (int i = 0; i < 4; i++) f[5 + i] = (unsigned char)(SSP_PROTOCOL_VERSION >> (8 * i));
    if (ssp__send(c->sock, f, 9) != 0) return -1;
    ssp__dec d; ssp_handle fds[SSP__MAX_FDS]; int nfds;
    int tag = ssp__recv(c->sock, f, &d, fds, &nfds);
    if (tag < 0) return -1;
    ssp__close_all(fds, nfds);
    if (tag == SSP__ERROR) return ssp__error(&d);
    if (tag != SSP__WELCOME) { errno = EPROTO; return -1; }
    ssp__u(&d, 4);
    ssp__str(&d, c->name, sizeof c->name);
    int ndev = (int)ssp__u(&d, 2);
    for (int i = 0; i < ndev; i++) {
        tag = ssp__recv(c->sock, f, &d, fds, &nfds);
        if (tag < 0) return -1;
        if (tag != SSP__DEVICE || nfds != 1) { ssp__close_all(fds, nfds); errno = EPROTO; return -1; }
        if (c->ndevices == SSP_MAX_DEVICES) { SSP__CLOSE(fds[0]); continue; }
        ssp_device *dv = &c->devices[c->ndevices++];
        dv->kind = (int)ssp__u(&d, 1);
        dv->backend = (int)ssp__u(&d, 1);
        ssp__str(&d, dv->name, sizeof dv->name);
        dv->fd = fds[0];
    }
    return 0;
}

ssp_handle ssp_device_fd(ssp_client *c, int kind, const char *name) {
    for (int i = 0; i < c->ndevices; i++) {
        ssp_device *d = &c->devices[i];
        if (d->kind == kind && strcmp(d->name, name) == 0) {
            if (d->fd < 0) { errno = EBUSY; return -1; }
            ssp_handle fd = d->fd; d->fd = -1; return fd;
        }
    }
    errno = EACCES;
    return -1;
}

static int ssp__open(ssp_client *c, int kind, const char *topic, ssp_topic *t) {
    unsigned char f[SSP__BUF];
    f[4] = SSP__OPEN; f[5] = (unsigned char)kind;
    if (ssp__send(c->sock, f, ssp__put_str(f, 6, topic)) != 0) return -1;
    ssp__dec d; ssp_handle fds[SSP__MAX_FDS]; int nfds;
    int tag = ssp__recv(c->sock, f, &d, fds, &nfds);
    if (tag < 0) return -1;
    if (tag == SSP__ERROR) { ssp__close_all(fds, nfds); return ssp__error(&d); }
    if (tag != SSP__GRANTED || nfds < SSP__GRANTED_HANDLES) {
        ssp__close_all(fds, nfds); errno = EPROTO; return -1;
    }
    char name[SSP_NAME_MAX];
    ssp__u(&d, 1); ssp__str(&d, name, sizeof name);
    memset(t, 0, sizeof *t);
    t->record_size = ssp__u(&d, 4);
    t->capacity = ssp__u(&d, 4);
    uint64_t ring_len = ssp__u64(&d), signal_len = ssp__u64(&d);
    t->ring_len = (size_t)ring_len;
    t->signal_len = (size_t)signal_len;
    t->cursor = SSP__NO_CURSOR;
    if (d.n >= 8) { /* protocol 4 flow fields */
        t->lossless = (int)(ssp__u(&d, 4) & 1);
        t->cursor = ssp__u(&d, 4);
    }
    if (!t->lossless) t->cursor = SSP__NO_CURSOR;
    /* Sizes in 64 bits with overflow checks: a bogus grant must fail here,
     * not wrap into a short ring that is then indexed past its end. */
    uint64_t stride = ((uint64_t)t->record_size + 16 + 63) / 64 * 64;
    uint64_t need = (uint64_t)t->capacity * stride; /* < 2^32 * 2^33 */
    if (d.bad || !t->record_size || !t->capacity || t->signal_len < 64 ||
        ring_len > SIZE_MAX || signal_len > SIZE_MAX ||
        need > UINT64_MAX - SSP__HEADER || ring_len < SSP__HEADER + need ||
        (t->lossless && t->signal_len < SSP__SIGNAL_LOSSLESS) ||
        (t->cursor != SSP__NO_CURSOR && nfds != SSP__GRANTED_HANDLES + 1) ||
        nfds - SSP__GRANTED_HANDLES > SSP_MAX_CURSORS) {
        ssp__close_all(fds, nfds); errno = EPROTO; return -1;
    }
    /* Cursor pages: a lossless publisher's read-only views, or a reader's
     * own page (writable); anything else is closed unmapped. */
    for (int i = SSP__GRANTED_HANDLES; i < nfds; i++) {
        unsigned char *p = NULL;
        if (t->lossless && (kind == 0 || t->cursor != SSP__NO_CURSOR))
            p = ssp__map(fds[i], SSP__CURSOR_PAGE, kind == 1);
        SSP__CLOSE(fds[i]);
        if (p) t->cursors[t->ncursors++] = p;
        else if (t->lossless && (kind == 0 || t->cursor != SSP__NO_CURSOR)) {
            for (uint32_t k = 0; k < t->ncursors; k++) ssp__unmap(t->cursors[k], SSP__CURSOR_PAGE);
            for (int k = i + 1; k < nfds; k++) SSP__CLOSE(fds[k]);
            SSP__CLOSE(fds[0]); SSP__CLOSE(fds[1]);
#ifdef _WIN32
            SSP__CLOSE(fds[2]); SSP__CLOSE(fds[3]);
#endif
            return -1;
        }
    }
    unsigned char *ring = ssp__map(fds[0], t->ring_len, kind == 0);
    unsigned char *sig = ssp__map(fds[1], t->signal_len, 1);
    SSP__CLOSE(fds[0]); SSP__CLOSE(fds[1]);
#ifdef _WIN32
    t->notify_event = (void *)fds[2];
    t->release_event = (void *)fds[3];
#endif
    if (!ring || !sig) {
        if (ring) ssp__unmap(ring, t->ring_len);
        if (sig) ssp__unmap(sig, t->signal_len);
        for (uint32_t k = 0; k < t->ncursors; k++) ssp__unmap(t->cursors[k], SSP__CURSOR_PAGE);
        t->ncursors = 0;
#ifdef _WIN32
        SSP__CLOSE(fds[2]); SSP__CLOSE(fds[3]);
#endif
        return -1;
    }
    t->ring = ring; t->signal = sig;
    t->next = __atomic_load_n(SSP__WSEQ(t), __ATOMIC_ACQUIRE);
    if (t->cursor != SSP__NO_CURSOR) {
        /* Hold the publisher back at a lower bound, announce the join (it
         * rescans cursors), then start at the newest record: nothing we
         * are told to read can be overwritten. */
        __atomic_store_n(SSP__OWN_CURSOR(t), t->next + 1, __ATOMIC_SEQ_CST);
        __atomic_fetch_add(SSP__JOINS(t), 1, __ATOMIC_SEQ_CST);
        t->next = __atomic_load_n(SSP__WSEQ(t), __ATOMIC_SEQ_CST);
        __atomic_store_n(SSP__OWN_CURSOR(t), t->next + 1, __ATOMIC_SEQ_CST);
        __atomic_fetch_add(SSP__RELEASE(t), 1, __ATOMIC_SEQ_CST);
        ssp__wake_on(SSP__RELEASE(t), SSP__RELEASE_EV(t));
    }
    return 0;
}

/* Early wake-ups in a row (a wait that ended before its slice with nothing
 * to do) after which a waiter sleeps 5 ms: anyone on the topic can bump the
 * words we wait on, and must not make us spin. */
#define SSP__EARLY_LIMIT 8u
static void ssp__note_early(unsigned *count, int early_and_idle) {
    if (!early_and_idle) { *count = 0; return; }
    if (++*count >= SSP__EARLY_LIMIT) {
#ifdef _WIN32
        Sleep(5);
#else
        struct timespec ts = {0, 5000000};
        nanosleep(&ts, NULL);
#endif
    }
}

/* Lossless subscriber: announce how far we have read; wake a publisher
 * waiting for room. */
static void ssp__moved(ssp_topic *t) {
    if (t->cursor == SSP__NO_CURSOR) return;
    __atomic_store_n(SSP__OWN_CURSOR(t), t->next + 1, __ATOMIC_SEQ_CST);
    if (__atomic_load_n(SSP__PWAIT(t), __ATOMIC_SEQ_CST) > 0) {
        __atomic_fetch_add(SSP__RELEASE(t), 1, __ATOMIC_SEQ_CST);
        ssp__wake_on(SSP__RELEASE(t), SSP__RELEASE_EV(t));
    }
}

/* How far the publisher may write: the lowest next sequence number of all
 * active readers, never above seq, plus capacity. Starting at seq keeps a
 * forged joins word harmless: a reader that joins after this scan starts
 * at seq or later. */
static uint64_t ssp__scan(ssp_topic *t, uint64_t seq) {
    uint64_t min = seq;
    for (uint32_t i = 0; i < t->ncursors; i++) {
        uint64_t c = __atomic_load_n(SSP__CURSOR(t, i), __ATOMIC_SEQ_CST);
        if (c != 0 && c - 1 < min) min = c - 1;
    }
    return min > UINT64_MAX - t->capacity ? UINT64_MAX : min + t->capacity;
}

/* Lossless publisher: waits until slot seq is no longer needed. */
static int ssp__wait_room(ssp_topic *t, uint64_t seq, int timeout_ms) {
    uint32_t joins = __atomic_load_n(SSP__JOINS(t), __ATOMIC_SEQ_CST);
    if (joins == t->joins_seen && seq < t->limit) return 0;
    t->joins_seen = joins;
    uint64_t end = ssp__now_ns() + (timeout_ms >= 0 ? (uint64_t)timeout_ms * 1000000u : 0);
    unsigned early = 0;
    for (;;) {
        t->limit = ssp__scan(t, seq);
        if (seq < t->limit) return 0;
        uint64_t left = 100000000u; /* rescan at least every 100 ms */
        if (timeout_ms >= 0) {
            uint64_t now = ssp__now_ns();
            if (now >= end) { errno = EAGAIN; return -1; }
            if (end - now < left) left = end - now;
        }
        __atomic_fetch_add(SSP__PWAIT(t), 1, __ATOMIC_SEQ_CST);
        uint32_t seen = __atomic_load_n(SSP__RELEASE(t), __ATOMIC_SEQ_CST);
        /* Re-check after announcing ourselves: a reader that moved its
         * cursor either is visible here or sees the waiter. */
        if (seq >= ssp__scan(t, seq)) {
            uint64_t start = ssp__now_ns();
            ssp__wait_on(SSP__RELEASE(t), SSP__RELEASE_EV(t), seen, left);
            ssp__note_early(&early, ssp__now_ns() - start < left && seq >= ssp__scan(t, seq));
        }
        __atomic_fetch_sub(SSP__PWAIT(t), 1, __ATOMIC_SEQ_CST);
        t->joins_seen = __atomic_load_n(SSP__JOINS(t), __ATOMIC_SEQ_CST);
    }
}

int ssp_publish(ssp_client *c, const char *topic, ssp_topic *t) { return ssp__open(c, 0, topic, t); }
int ssp_subscribe(ssp_client *c, const char *topic, ssp_topic *t) { return ssp__open(c, 1, topic, t); }

static unsigned char *ssp__slot(ssp_topic *t, uint64_t seq) {
    size_t stride = (16 + t->record_size + 63) / 64 * 64;
    return t->ring + SSP__HEADER + (size_t)(seq % t->capacity) * stride;
}

int ssp_send(ssp_topic *t, const void *data, size_t len) { return ssp_send_timeout(t, data, len, -1); }

int ssp_send_timeout(ssp_topic *t, const void *data, size_t len, int timeout_ms) {
    void *p;
    if (ssp_send_begin(t, len, &p, timeout_ms) != 0) return -1;
    memcpy(p, data, len);
    return ssp_send_commit(t);
}

int ssp_send_begin(ssp_topic *t, size_t len, void **ptr, int timeout_ms) {
    if (t->lent) { errno = EBUSY; return -1; }
    if (len > t->record_size) { errno = EMSGSIZE; return -1; }
    uint64_t seq = __atomic_load_n(SSP__WSEQ(t), __ATOMIC_RELAXED);
    if (t->lossless && ssp__wait_room(t, seq, timeout_ms) != 0) return -1;
    unsigned char *s = ssp__slot(t, seq);
    __atomic_store_n((uint64_t *)s, 2 * seq + 1, __ATOMIC_RELAXED);
    __atomic_thread_fence(__ATOMIC_RELEASE);
    t->lent = s;
    t->lent_len = len;
    t->lent_at = seq;
    *ptr = s + 16;
    return 0;
}

int ssp_send_commit(ssp_topic *t) {
    unsigned char *s = t->lent;
    if (!s) { errno = EINVAL; return -1; }
    uint64_t seq = t->lent_at;
    uint32_t l = (uint32_t)t->lent_len;
    memcpy(s + 8, &l, 4);
    __atomic_store_n((uint64_t *)s, 2 * seq + 2, __ATOMIC_RELEASE);
    __atomic_store_n(SSP__WSEQ(t), seq + 1, __ATOMIC_SEQ_CST);
    __atomic_fetch_add(SSP__NOTIFY(t), 1, __ATOMIC_SEQ_CST);
    t->lent = NULL;
    if (__atomic_load_n(SSP__WAITERS(t), __ATOMIC_SEQ_CST) > 0)
        ssp__wake(t);
    return 0;
}

void ssp_send_abort(ssp_topic *t) { t->lent = NULL; }

/* Finds the next complete record (skipping and counting overwritten ones):
 * its slot, length and expected stamp; -1 if nothing new. */
static int ssp__next(ssp_topic *t, unsigned char **slot, uint32_t *len, uint64_t *expect) {
    for (;;) {
        uint64_t w = __atomic_load_n(SSP__WSEQ(t), __ATOMIC_ACQUIRE);
        if (t->next >= w) return -1;
        if (w - t->next > t->capacity) {
            t->lost += w - t->capacity - t->next;
            t->next = w - t->capacity;
        }
        unsigned char *s = ssp__slot(t, t->next);
        uint64_t e = 2 * t->next + 2;
        if (__atomic_load_n((uint64_t *)s, __ATOMIC_ACQUIRE) != e) {
            t->lost++; t->next++; ssp__moved(t); continue;
        }
        uint32_t l;
        memcpy(&l, s + 8, 4);
        if (l > t->record_size) l = t->record_size;
        *slot = s; *len = l; *expect = e;
        return 0;
    }
}

/* Whether slot s still holds the record stamped expect. */
static int ssp__intact(unsigned char *s, uint64_t expect) {
    __atomic_thread_fence(__ATOMIC_ACQUIRE);
    return __atomic_load_n((uint64_t *)s, __ATOMIC_RELAXED) == expect;
}

/* Moves past the current record, counting it lost unless intact. */
static void ssp__advance(ssp_topic *t, int intact) {
    if (!intact) t->lost++;
    t->next++;
    ssp__moved(t);
}

static int ssp__try(ssp_topic *t, void *buf, size_t cap) {
    for (;;) {
        unsigned char *s; uint32_t len; uint64_t expect;
        if (ssp__next(t, &s, &len, &expect) != 0) return -1;
        memcpy(buf, s + 16, len < cap ? len : cap);
        int ok = ssp__intact(s, expect);
        ssp__advance(t, ok);
        if (ok) return (int)len;
    }
}

/* ssp_recv_begin's attempt: lends the next record, if any. */
static int ssp__try_lend(ssp_topic *t, void *unused, size_t cap) {
    (void)unused; (void)cap;
    unsigned char *s; uint32_t len; uint64_t expect;
    if (ssp__next(t, &s, &len, &expect) != 0) return -1;
    t->lent = s; t->lent_len = len; t->lent_at = expect;
    return 0;
}

#define SSP__SLICE_MIN_NS 5000000u
#define SSP__SLICE_MAX_NS 4000000000u

static int ssp__await(ssp_topic *t, int (*attempt)(ssp_topic *, void *, size_t),
                      void *buf, size_t cap, int timeout_ms);

int ssp_recv(ssp_topic *t, void *buf, size_t cap, int timeout_ms) {
    return ssp__await(t, ssp__try, buf, cap, timeout_ms);
}

int ssp_recv_begin(ssp_topic *t, const void **ptr, size_t *len, int timeout_ms) {
    if (t->lent) { errno = EBUSY; return -1; }
    if (ssp__await(t, ssp__try_lend, NULL, 0, timeout_ms) < 0) return -1;
    *ptr = t->lent + 16;
    *len = t->lent_len;
    return 0;
}

int ssp_recv_end(ssp_topic *t) {
    if (!t->lent) { errno = EINVAL; return -1; }
    int ok = ssp__intact(t->lent, t->lent_at);
    t->lent = NULL;
    ssp__advance(t, ok);
    return ok;
}

/* Calls attempt until it returns >= 0, sleeping on the notify word in
 * between, for at most timeout_ms (-1 = forever). */
static int ssp__await(ssp_topic *t, int (*attempt)(ssp_topic *, void *, size_t),
                      void *buf, size_t cap, int timeout_ms) {
    uint64_t end = ssp__now_ns() + (timeout_ms >= 0 ? (uint64_t)timeout_ms * 1000000u : 0);
    unsigned early = 0;
    for (;;) {
        uint32_t seen = __atomic_load_n(SSP__NOTIFY(t), __ATOMIC_SEQ_CST);
        int n = attempt(t, buf, cap);
        if (n >= 0) return n;
        uint64_t left = 3600ull * 1000000000ull;
        if (timeout_ms >= 0) {
            uint64_t now = ssp__now_ns();
            if (now >= end) { errno = EAGAIN; return -1; }
            left = end - now;
        }
        /* Any reader can zero the waiter count, and then the publisher
         * wakes no one: sleep in slices that drop to the minimum after a
         * missed wake-up and double while quiet (D-085). */
        if (t->slice_ns < SSP__SLICE_MIN_NS) t->slice_ns = SSP__SLICE_MIN_NS;
        uint64_t slice = left < t->slice_ns ? left : t->slice_ns;
        __atomic_fetch_add(SSP__WAITERS(t), 1, __ATOMIC_SEQ_CST);
        if (__atomic_load_n(SSP__WSEQ(t), __ATOMIC_SEQ_CST) <= t->next) {
            uint64_t start = ssp__now_ns();
            ssp__wait(t, seen, slice);
            ssp__note_early(&early, ssp__now_ns() - start < slice &&
                                        __atomic_load_n(SSP__WSEQ(t), __ATOMIC_SEQ_CST) <= t->next);
            if (ssp__now_ns() - start >= slice) {
                if (__atomic_load_n(SSP__WSEQ(t), __ATOMIC_SEQ_CST) > t->next)
                    t->slice_ns = SSP__SLICE_MIN_NS;
                else if (t->slice_ns < SSP__SLICE_MAX_NS / 2)
                    t->slice_ns *= 2;
                else
                    t->slice_ns = SSP__SLICE_MAX_NS;
            }
        }
        __atomic_fetch_sub(SSP__WAITERS(t), 1, __ATOMIC_SEQ_CST);
    }
}

ssp_handle ssp_connect(ssp_client *c, const char *addr) {
#ifdef _WIN32
    /* The runtime does not broker sockets on Windows yet. */
    (void)c; (void)addr;
    errno = ENOSYS;
    return -1;
#else
    unsigned char f[SSP__BUF];
    f[4] = SSP__CONNECT;
    if (ssp__send(c->sock, f, ssp__put_str(f, 5, addr)) != 0) return -1;
    ssp__dec d; ssp_handle fds[SSP__MAX_FDS]; int nfds;
    int tag = ssp__recv(c->sock, f, &d, fds, &nfds);
    if (tag < 0) return -1;
    if (tag == SSP__ERROR) { ssp__close_all(fds, nfds); return ssp__error(&d); }
    if (tag != SSP__CONNECTED || nfds != 1) { ssp__close_all(fds, nfds); errno = EPROTO; return -1; }
    return fds[0];
#endif
}

void ssp_close(ssp_topic *t) {
    if (t->signal && t->cursor != SSP__NO_CURSOR) {
        /* A lossless reader stops holding back the publisher. */
        __atomic_store_n(SSP__OWN_CURSOR(t), 0, __ATOMIC_SEQ_CST);
        __atomic_fetch_add(SSP__RELEASE(t), 1, __ATOMIC_SEQ_CST);
        ssp__wake_on(SSP__RELEASE(t), SSP__RELEASE_EV(t));
        t->cursor = SSP__NO_CURSOR;
    }
    t->lent = NULL;
    for (uint32_t i = 0; i < t->ncursors; i++) ssp__unmap(t->cursors[i], SSP__CURSOR_PAGE);
    t->ncursors = 0;
    if (t->ring) ssp__unmap(t->ring, t->ring_len);
    if (t->signal) ssp__unmap(t->signal, t->signal_len);
    t->ring = t->signal = NULL;
#ifdef _WIN32
    if (t->notify_event) CloseHandle((HANDLE)t->notify_event);
    if (t->release_event) CloseHandle((HANDLE)t->release_event);
    t->notify_event = t->release_event = NULL;
#endif
}

#endif /* SERVESLOT_IMPLEMENTATION */
#endif /* SERVESLOT_H */
