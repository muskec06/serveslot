/* Zero-copy baseline (faz-9/01), C SDK side: `zc pub|sub <size> <n>` on
 * topic "z". Same work as the Rust testee's `zc`: the producer fills the
 * whole record (byte = sequence number, u64 sequence first), the consumer
 * sums its u64 words. Prints
 * `zc <role> copy size=<n> n=<n> secs=<wall> cpu_ms=<cpu> sum=<x>`. */
#define _GNU_SOURCE
#define SERVESLOT_IMPLEMENTATION
#include "serveslot_plugin.h"

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <time.h>
#include <unistd.h>

static double now(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ts.tv_sec + ts.tv_nsec / 1e9;
}

static long cpu_ms(void) {
    struct rusage u;
    getrusage(RUSAGE_SELF, &u);
    return (u.ru_utime.tv_sec + u.ru_stime.tv_sec) * 1000L +
           (u.ru_utime.tv_usec + u.ru_stime.tv_usec) / 1000L;
}

static void fill(unsigned char *b, size_t size, uint64_t seq) {
    memset(b, (int)(seq & 0xff), size);
    memcpy(b, &seq, sizeof seq);
}

static uint64_t consume(const unsigned char *b, size_t len) {
    uint64_t s = 0, w;
    for (size_t i = 0; i + 8 <= len; i += 8) { memcpy(&w, b + i, 8); s += w; }
    return s;
}

int main(int argc, char **argv) {
    if (argc != 4) { fprintf(stderr, "usage: zc pub|sub <size> <n>\n"); return 2; }
    setvbuf(stdout, NULL, _IONBF, 0);
    size_t size = (size_t)atol(argv[2]);
    long n = atol(argv[3]);
    unsigned char *buf = malloc(size);
    ssp_client c;
    ssp_topic t;
    if (!buf || ssp_init(&c) != 0) { perror("init"); return 1; }
    int pub = strcmp(argv[1], "pub") == 0;
    if (pub) {
        if (ssp_publish(&c, "z", &t) != 0) { perror("ssp_publish"); return 1; }
        usleep(1500000); /* readers join first */
        double t0 = now();
        for (long i = 0; i < n; i++) {
            fill(buf, size, (uint64_t)i);
            if (ssp_send(&t, buf, size) != 0) { perror("ssp_send"); return 1; }
        }
        printf("zc pub copy size=%zu n=%ld secs=%.6f cpu_ms=%ld sum=0\n", size, n, now() - t0, cpu_ms());
    } else {
        if (ssp_subscribe(&c, "z", &t) != 0) { perror("ssp_subscribe"); return 1; }
        printf("ready zc sub\n");
        uint64_t sum = 0;
        double t0 = 0;
        for (long i = 0; i < n; i++) {
            int len = ssp_recv(&t, buf, size, -1);
            if (len < 0) { perror("ssp_recv"); return 1; }
            if (i == 0) t0 = now();
            sum += consume(buf, (size_t)len);
        }
        printf("zc sub copy size=%zu n=%ld secs=%.6f cpu_ms=%ld sum=%" PRIu64 "\n", size, n, now() - t0,
               cpu_ms(), sum);
        ssp_close(&t); /* a lossless reader stops holding back the publisher */
    }
    for (;;) pause();
}
