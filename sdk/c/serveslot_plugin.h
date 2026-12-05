/* SPDX-License-Identifier: AGPL-3.0-only
 * Copyright (C) 2026 muskec06 (https://github.com/muskec06/serveslot) */
/*
 * serveslot_plugin.h - single-header C client for Serveslot plugins (protocol 3).
 *
 * In exactly one .c file:   #define _GNU_SOURCE   (before any #include)
 *                           #define SERVESLOT_IMPLEMENTATION
 *                           #include "serveslot_plugin.h"
 * Linux and macOS; needs GCC/Clang __atomic builtins. No allocation after
 * ssp_init. See docs/PROTOCOL.md for the wire format.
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
 */
#ifndef SERVESLOT_H
#define SERVESLOT_H

#include <stddef.h>
#include <stdint.h>

#define SSP_PROTOCOL_VERSION 3
#define SSP_MAX_DEVICES 16
#define SSP_NAME_MAX 128

enum ssp_device_kind { SSP_SERIAL = 0, SSP_I2C = 1, SSP_GPIO = 2 };

typedef struct {
    int kind;
    int backend; /* 0 kernel, 1 in-memory fake */
    char name[SSP_NAME_MAX];
    int fd;      /* -1 once taken */
} ssp_device;

typedef struct {
    int sock;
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
} ssp_topic;

int ssp_init(ssp_client *c);
/* Takes ownership of a device fd declared in the manifest (once). */
int ssp_device_fd(ssp_client *c, int kind, const char *name);
int ssp_publish(ssp_client *c, const char *topic, ssp_topic *t);
int ssp_subscribe(ssp_client *c, const char *topic, ssp_topic *t);
/* Publishes len <= record_size bytes; returns 0. */
int ssp_send(ssp_topic *t, const void *data, size_t len);
/* Copies the next record (truncated to cap) and returns its length;
 * waits up to timeout_ms (-1 = forever); returns -1 with errno EAGAIN on
 * timeout. */
int ssp_recv(ssp_topic *t, void *buf, size_t cap, int timeout_ms);
/* TCP connection to a peer listed under needs.connect; returns the fd. */
int ssp_connect(ssp_client *c, const char *addr);
void ssp_close(ssp_topic *t);

#ifdef SERVESLOT_IMPLEMENTATION

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

/* Platform: Linux uses a SOCK_SEQPACKET control socket and futex; macOS a
 * stream socket (each message is read as its 4-byte length, then the body;
 * fds arrive with the first bytes) and __ulock_wait/__ulock_wake. */
#if defined(__linux__)
#include <linux/futex.h>
#include <sys/syscall.h>
#define SSP__STREAM 0
#define SSP__SEND_FLAGS MSG_NOSIGNAL
#define SSP__RECV_FLAGS MSG_CMSG_CLOEXEC
static void ssp__wait(uint32_t *word, uint32_t seen, const struct timespec *left) {
    syscall(SYS_futex, word, FUTEX_WAIT, seen, left, NULL, 0);
}
static void ssp__wake(uint32_t *word) {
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
static void ssp__wait(uint32_t *word, uint32_t seen, const struct timespec *left) {
    uint64_t us = (uint64_t)left->tv_sec * 1000000u + (uint64_t)left->tv_nsec / 1000u;
    if (us == 0) us = 1; /* 0 would mean "no timeout" */
    if (us > UINT32_MAX) us = UINT32_MAX;
    __ulock_wait(SSP__UL_COMPARE_AND_WAIT_SHARED, word, seen, (uint32_t)us);
}
static void ssp__wake(uint32_t *word) {
    __ulock_wake(SSP__UL_COMPARE_AND_WAIT_SHARED | SSP__ULF_WAKE_ALL, word, 0);
}
#else
#error "serveslot_plugin.h supports Linux and macOS"
#endif

#define SSP__MAX_FRAME 4096
#define SSP__HEADER 128
#define SSP__OFF_WRITE_SEQ 64

enum { SSP__HELLO = 1, SSP__WELCOME = 2, SSP__OPEN = 3, SSP__GRANTED = 4,
       SSP__ERROR = 5, SSP__DEVICE = 6, SSP__CONNECT = 7, SSP__CONNECTED = 8 };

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

/* Encodes tag + payload behind a length prefix and sends it. */
static int ssp__send(int sock, unsigned char *frame, size_t len) {
    uint32_t rest = (uint32_t)(len - 4);
    for (int i = 0; i < 4; i++) frame[i] = (unsigned char)(rest >> (8 * i));
    size_t done = 0;
    while (done < len) {
        ssize_t r = send(sock, frame + done, len - done, SSP__SEND_FLAGS);
        if (r < 0 && errno == EINTR) continue;
        if (r <= 0) return -1;
        done += (size_t)r;
    }
    return 0;
}
static size_t ssp__put_str(unsigned char *f, size_t at, const char *s) {
    size_t n = strlen(s);
    if (n > SSP__MAX_FRAME - at - 2) n = SSP__MAX_FRAME - at - 2;
    f[at] = (unsigned char)n; f[at + 1] = (unsigned char)(n >> 8);
    memcpy(f + at + 2, s, n);
    return at + 2 + n;
}

/* One recvmsg: up to cap bytes, collecting fds (up to 4 in total). */
static ssize_t ssp__recvmsg(int sock, unsigned char *buf, size_t cap, int *fds, int *nfds) {
    char ctl[CMSG_SPACE(4 * sizeof(int))];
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
                if (*nfds < 4) fds[(*nfds)++] = fd; else close(fd);
            }
        }
    }
    return n;
}

/* Receives one message; returns its tag and fills fds (up to 4). */
static int ssp__recv(int sock, unsigned char *buf, ssp__dec *d, int *fds, int *nfds) {
    *nfds = 0;
    ssize_t n;
    if (!SSP__STREAM) {
        n = ssp__recvmsg(sock, buf, SSP__MAX_FRAME, fds, nfds);
        if (n < 0) return -1;
    } else {
        size_t got = 0, want = 4;
        while (got < want) {
            ssize_t k = ssp__recvmsg(sock, buf + got, want - got, fds, nfds);
            if (k < 0) return -1;
            got += (size_t)k;
            if (got == 4 && want == 4) {
                uint32_t body = ssp__le(buf, 4);
                if (body > SSP__MAX_FRAME - 4) { errno = EPROTO; return -1; }
                want = 4 + body;
            }
        }
        n = (ssize_t)got;
    }
    d->p = buf; d->n = (size_t)n; d->bad = 0;
    if (ssp__u(d, 4) != (uint32_t)n - 4) { errno = EPROTO; return -1; }
    return (int)ssp__u(d, 1);
}

static int ssp__error(ssp__dec *d) {
    uint32_t code = ssp__u(d, 2);
    errno = code == 3 ? EACCES : code == 4 ? ENOENT : code == 6 ? ECONNREFUSED : EPROTO;
    return -1;
}

int ssp_init(ssp_client *c) {
    memset(c, 0, sizeof *c);
    const char *fd = getenv("SERVESLOT_CONTROL_FD");
    if (!fd) { errno = ENOTCONN; return -1; }
    c->sock = atoi(fd);
#ifdef SO_NOSIGPIPE
    { int one = 1; setsockopt(c->sock, SOL_SOCKET, SO_NOSIGPIPE, &one, sizeof one); }
#endif
    unsigned char f[SSP__MAX_FRAME];
    f[4] = SSP__HELLO;
    for (int i = 0; i < 4; i++) f[5 + i] = (unsigned char)(SSP_PROTOCOL_VERSION >> (8 * i));
    if (ssp__send(c->sock, f, 9) != 0) return -1;
    ssp__dec d; int fds[4], nfds;
    int tag = ssp__recv(c->sock, f, &d, fds, &nfds);
    if (tag < 0) return -1;
    if (tag == SSP__ERROR) return ssp__error(&d);
    if (tag != SSP__WELCOME) { errno = EPROTO; return -1; }
    ssp__u(&d, 4);
    ssp__str(&d, c->name, sizeof c->name);
    int ndev = (int)ssp__u(&d, 2);
    for (int i = 0; i < ndev; i++) {
        tag = ssp__recv(c->sock, f, &d, fds, &nfds);
        if (tag < 0) return -1;
        if (tag != SSP__DEVICE || nfds != 1) { errno = EPROTO; return -1; }
        if (c->ndevices == SSP_MAX_DEVICES) { close(fds[0]); continue; }
        ssp_device *dv = &c->devices[c->ndevices++];
        dv->kind = (int)ssp__u(&d, 1);
        dv->backend = (int)ssp__u(&d, 1);
        ssp__str(&d, dv->name, sizeof dv->name);
        dv->fd = fds[0];
    }
    return 0;
}

int ssp_device_fd(ssp_client *c, int kind, const char *name) {
    for (int i = 0; i < c->ndevices; i++) {
        ssp_device *d = &c->devices[i];
        if (d->kind == kind && strcmp(d->name, name) == 0) {
            if (d->fd < 0) { errno = EBUSY; return -1; }
            int fd = d->fd; d->fd = -1; return fd;
        }
    }
    errno = EACCES;
    return -1;
}

static int ssp__open(ssp_client *c, int kind, const char *topic, ssp_topic *t) {
    unsigned char f[SSP__MAX_FRAME];
    f[4] = SSP__OPEN; f[5] = (unsigned char)kind;
    if (ssp__send(c->sock, f, ssp__put_str(f, 6, topic)) != 0) return -1;
    ssp__dec d; int fds[4], nfds;
    int tag = ssp__recv(c->sock, f, &d, fds, &nfds);
    if (tag < 0) return -1;
    if (tag == SSP__ERROR) return ssp__error(&d);
    if (tag != SSP__GRANTED || nfds != 2) { errno = EPROTO; return -1; }
    char name[SSP_NAME_MAX];
    ssp__u(&d, 1); ssp__str(&d, name, sizeof name);
    memset(t, 0, sizeof *t);
    t->record_size = ssp__u(&d, 4);
    t->capacity = ssp__u(&d, 4);
    t->ring_len = (size_t)ssp__u64(&d);
    t->signal_len = (size_t)ssp__u64(&d);
    size_t stride = (16 + t->record_size + 63) / 64 * 64;
    if (d.bad || !t->record_size || !t->capacity || t->signal_len < 64 ||
        t->ring_len < SSP__HEADER + t->capacity * stride) {
        close(fds[0]); close(fds[1]); errno = EPROTO; return -1;
    }
    int prot = kind == 0 ? PROT_READ | PROT_WRITE : PROT_READ;
    void *ring = mmap(NULL, t->ring_len, prot, MAP_SHARED, fds[0], 0);
    void *sig = mmap(NULL, t->signal_len, PROT_READ | PROT_WRITE, MAP_SHARED, fds[1], 0);
    close(fds[0]); close(fds[1]);
    if (ring == MAP_FAILED || sig == MAP_FAILED) {
        if (ring != MAP_FAILED) munmap(ring, t->ring_len);
        if (sig != MAP_FAILED) munmap(sig, t->signal_len);
        return -1;
    }
    t->ring = ring; t->signal = sig;
    t->next = __atomic_load_n((uint64_t *)(t->ring + SSP__OFF_WRITE_SEQ), __ATOMIC_ACQUIRE);
    return 0;
}

int ssp_publish(ssp_client *c, const char *topic, ssp_topic *t) { return ssp__open(c, 0, topic, t); }
int ssp_subscribe(ssp_client *c, const char *topic, ssp_topic *t) { return ssp__open(c, 1, topic, t); }

static unsigned char *ssp__slot(ssp_topic *t, uint64_t seq) {
    size_t stride = (16 + t->record_size + 63) / 64 * 64;
    return t->ring + SSP__HEADER + (size_t)(seq % t->capacity) * stride;
}
#define SSP__WSEQ(t) ((uint64_t *)((t)->ring + SSP__OFF_WRITE_SEQ))
#define SSP__NOTIFY(t) ((uint32_t *)((t)->signal))
#define SSP__WAITERS(t) ((uint32_t *)((t)->signal + 4))

int ssp_send(ssp_topic *t, const void *data, size_t len) {
    if (len > t->record_size) { errno = EMSGSIZE; return -1; }
    uint64_t seq = __atomic_load_n(SSP__WSEQ(t), __ATOMIC_RELAXED);
    unsigned char *s = ssp__slot(t, seq);
    __atomic_store_n((uint64_t *)s, 2 * seq + 1, __ATOMIC_RELAXED);
    __atomic_thread_fence(__ATOMIC_RELEASE);
    uint32_t l = (uint32_t)len;
    memcpy(s + 8, &l, 4);
    memcpy(s + 16, data, len);
    __atomic_store_n((uint64_t *)s, 2 * seq + 2, __ATOMIC_RELEASE);
    __atomic_store_n(SSP__WSEQ(t), seq + 1, __ATOMIC_SEQ_CST);
    __atomic_fetch_add(SSP__NOTIFY(t), 1, __ATOMIC_SEQ_CST);
    if (__atomic_load_n(SSP__WAITERS(t), __ATOMIC_SEQ_CST) > 0)
        ssp__wake(SSP__NOTIFY(t));
    return 0;
}

static int ssp__try(ssp_topic *t, void *buf, size_t cap) {
    for (;;) {
        uint64_t w = __atomic_load_n(SSP__WSEQ(t), __ATOMIC_ACQUIRE);
        if (t->next >= w) return -1;
        if (w - t->next > t->capacity) {
            t->lost += w - t->capacity - t->next;
            t->next = w - t->capacity;
        }
        unsigned char *s = ssp__slot(t, t->next);
        uint64_t expect = 2 * t->next + 2;
        if (__atomic_load_n((uint64_t *)s, __ATOMIC_ACQUIRE) != expect) {
            t->lost++; t->next++; continue;
        }
        uint32_t len;
        memcpy(&len, s + 8, 4);
        if (len > t->record_size) len = t->record_size;
        memcpy(buf, s + 16, len < cap ? len : cap);
        __atomic_thread_fence(__ATOMIC_ACQUIRE);
        if (__atomic_load_n((uint64_t *)s, __ATOMIC_RELAXED) != expect) {
            t->lost++; t->next++; continue;
        }
        t->next++;
        return (int)len;
    }
}

int ssp_recv(ssp_topic *t, void *buf, size_t cap, int timeout_ms) {
    struct timespec end;
    clock_gettime(CLOCK_MONOTONIC, &end);
    if (timeout_ms >= 0) {
        end.tv_sec += timeout_ms / 1000;
        end.tv_nsec += (long)(timeout_ms % 1000) * 1000000L;
        if (end.tv_nsec >= 1000000000L) { end.tv_sec++; end.tv_nsec -= 1000000000L; }
    }
    for (;;) {
        uint32_t seen = __atomic_load_n(SSP__NOTIFY(t), __ATOMIC_SEQ_CST);
        int n = ssp__try(t, buf, cap);
        if (n >= 0) return n;
        struct timespec left = { 3600, 0 };
        if (timeout_ms >= 0) {
            struct timespec now;
            clock_gettime(CLOCK_MONOTONIC, &now);
            left.tv_sec = end.tv_sec - now.tv_sec;
            left.tv_nsec = end.tv_nsec - now.tv_nsec;
            if (left.tv_nsec < 0) { left.tv_sec--; left.tv_nsec += 1000000000L; }
            if (left.tv_sec < 0) { errno = EAGAIN; return -1; }
        }
        __atomic_fetch_add(SSP__WAITERS(t), 1, __ATOMIC_SEQ_CST);
        if (__atomic_load_n(SSP__WSEQ(t), __ATOMIC_SEQ_CST) <= t->next)
            ssp__wait(SSP__NOTIFY(t), seen, &left);
        __atomic_fetch_sub(SSP__WAITERS(t), 1, __ATOMIC_SEQ_CST);
    }
}

int ssp_connect(ssp_client *c, const char *addr) {
    unsigned char f[SSP__MAX_FRAME];
    f[4] = SSP__CONNECT;
    if (ssp__send(c->sock, f, ssp__put_str(f, 5, addr)) != 0) return -1;
    ssp__dec d; int fds[4], nfds;
    int tag = ssp__recv(c->sock, f, &d, fds, &nfds);
    if (tag < 0) return -1;
    if (tag == SSP__ERROR) return ssp__error(&d);
    if (tag != SSP__CONNECTED || nfds != 1) { errno = EPROTO; return -1; }
    return fds[0];
}

void ssp_close(ssp_topic *t) {
    if (t->ring) munmap(t->ring, t->ring_len);
    if (t->signal) munmap(t->signal, t->signal_len);
    t->ring = t->signal = NULL;
}

#endif /* SERVESLOT_IMPLEMENTATION */
#endif /* SERVESLOT_H */
