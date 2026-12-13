/* Desktop demo plugin (C): inverts a grey frame. Records are a 16-byte
 * header (seq u64, time u64) followed by the pixels; the header is kept.
 * `invert <in-topic> <out-topic>`; `invert --stdio` reads and writes the same
 * records framed as u32 length (little-endian) + bytes on stdin/stdout, for
 * the socket comparison (scripts/desktop_bench.py).
 * On the bus it reads and writes in place (ssp_recv_begin / ssp_send_begin).
 * Build: cc -O2 -I sdk/c -o invert examples/desktop/invert.c */
#define _GNU_SOURCE
#define SERVESLOT_IMPLEMENTATION
#include "serveslot_plugin.h"

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static void invert(unsigned char *buf, size_t n) {
    for (size_t i = 16; i < n; i++) buf[i] = (unsigned char)(255 - buf[i]);
}

/* The same from src into dst (header copied): reads the input record where
 * it lies in its ring and writes the output straight into the next. */
static void invert_to(unsigned char *dst, const unsigned char *src, size_t n) {
    memcpy(dst, src, 16);
    for (size_t i = 16; i < n; i++) dst[i] = (unsigned char)(255 - src[i]);
}

static int full(ssize_t (*io)(int, void *, size_t), int fd, unsigned char *p, size_t n) {
    while (n) {
        ssize_t r = io(fd, p, n);
        if (r <= 0) return -1;
        p += r;
        n -= (size_t)r;
    }
    return 0;
}

static ssize_t write_io(int fd, void *p, size_t n) { return write(fd, p, n); }

static int stdio_loop(void) {
    size_t cap = 0;
    unsigned char *buf = NULL;
    for (;;) {
        uint32_t len;
        if (full(read, 0, (unsigned char *)&len, 4) != 0) return 0;
        if (len > cap) {
            free(buf);
            cap = len;
            if (!(buf = malloc(cap))) return 1;
        }
        if (full(read, 0, buf, len) != 0) return 0;
        if (len > 16) invert(buf, len);
        if (full(write_io, 1, (unsigned char *)&len, 4) != 0 || full(write_io, 1, buf, len) != 0) return 0;
    }
}

int main(int argc, char **argv) {
    if (argc == 2 && strcmp(argv[1], "--stdio") == 0) return stdio_loop();
    if (argc != 3) {
        fprintf(stderr, "usage: invert <in-topic> <out-topic>\n");
        return 2;
    }
    ssp_client c;
    ssp_topic in, out;
    if (ssp_init(&c) != 0 || ssp_subscribe(&c, argv[1], &in) != 0 || ssp_publish(&c, argv[2], &out) != 0) {
        perror("invert: serveslot");
        return 1;
    }
    printf("invert ready: %s -> %s\n", argv[1], argv[2]);
    fflush(stdout);
    for (;;) {
        /* No copy (faz-9/06a): borrow the input record, lend the output slot. */
        const void *src;
        size_t n;
        void *dst;
        if (ssp_recv_begin(&in, &src, &n, -1) != 0) continue;
        if (n <= 16 || ssp_send_begin(&out, n, &dst, -1) != 0) {
            ssp_recv_end(&in);
            continue;
        }
        invert_to(dst, src, n);
        /* A lossy input may be overwritten while read: drop the torn frame. */
        if (ssp_recv_end(&in) == 1)
            ssp_send_commit(&out);
        else
            ssp_send_abort(&out);
    }
}
