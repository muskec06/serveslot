/* Example C plugin. `counter pub <topic> <interval-us>` publishes u64
 * 0, 1, 2, ... forever; `counter sub <topic> <n>` reads n records and
 * prints a summary line. `lend-pub` and `lend` do the same without copies:
 * the record is written and read in place in the ring (ssp_send_begin /
 * ssp_recv_begin). Build: cc -O2 -I sdk/c -o counter examples/c/counter.c */
#define _GNU_SOURCE
#define SERVESLOT_IMPLEMENTATION
#include "serveslot_plugin.h"

#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifdef _WIN32
/* windows.h comes with the SDK implementation. Sleep() rounds to the
 * timer tick, so short intervals spin on the performance counter. */
static void sleep_us(unsigned us) {
    LARGE_INTEGER f, t0, t;
    QueryPerformanceFrequency(&f);
    QueryPerformanceCounter(&t0);
    do { SwitchToThread(); QueryPerformanceCounter(&t); }
    while ((t.QuadPart - t0.QuadPart) * 1000000 / f.QuadPart < us);
}
static void idle(void) { for (;;) Sleep(INFINITE); }
#else
#include <unistd.h>
static void sleep_us(unsigned us) { usleep(us); }
static void idle(void) { for (;;) pause(); }
#endif

int main(int argc, char **argv) {
    if (argc != 4) {
        fprintf(stderr, "usage: counter pub|lend-pub <topic> <interval-us> | sub|lend <topic> <n>\n");
        return 2;
    }
    setvbuf(stdout, NULL, _IONBF, 0); /* MSVC has no line buffering */
    ssp_client c;
    if (ssp_init(&c) != 0) { perror("ssp_init"); return 1; }
    ssp_topic t;
    int lend = strncmp(argv[1], "lend", 4) == 0;
    if (strcmp(argv[1], "pub") == 0 || strcmp(argv[1], "lend-pub") == 0) {
        if (ssp_publish(&c, argv[2], &t) != 0) { perror("ssp_publish"); return 1; }
        printf("ready c pub %s\n", c.name);
        unsigned interval = (unsigned)atoi(argv[3]);
        for (uint64_t i = 0;; i++) {
            if (lend) {
                void *slot;
                if (ssp_send_begin(&t, sizeof i, &slot, -1) == 0) {
                    memcpy(slot, &i, sizeof i); /* write in place */
                    ssp_send_commit(&t);
                }
            } else {
                ssp_send(&t, &i, sizeof i);
            }
            sleep_us(interval);
        }
    }
    if (ssp_subscribe(&c, argv[2], &t) != 0) { perror("ssp_subscribe"); return 1; }
    printf("ready c sub %s\n", c.name);
    long n = atol(argv[3]);
    uint64_t first = 0, prev = 0, v = 0, gaps = 0;
    for (long i = 0; i < n; i++) {
        if (lend) {
            const void *rec;
            size_t len;
            if (ssp_recv_begin(&t, &rec, &len, -1) != 0) { perror("ssp_recv_begin"); return 1; }
            /* Copy what we use: the bytes stay in shared memory. */
            v = 0;
            memcpy(&v, rec, len < sizeof v ? len : sizeof v);
            if (ssp_recv_end(&t) != 1) { i--; continue; } /* overwritten: counted in lost */
        } else if (ssp_recv(&t, &v, sizeof v, -1) < 0) {
            perror("ssp_recv");
            return 1;
        }
        if (i == 0) first = v;
        else if (v != prev + 1) gaps++;
        prev = v;
    }
    printf("summary c n=%ld first=%" PRIu64 " last=%" PRIu64 " gaps=%" PRIu64 " lost=%" PRIu64 "\n",
           n, first, prev, gaps, t.lost);
    ssp_close(&t); /* a lossless reader stops holding back the publisher */
    idle();
}
