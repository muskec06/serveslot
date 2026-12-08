/* Desktop demo plugin (C): inverts a grey frame. Records are a 16-byte
 * header (seq u64, time u64) followed by the pixels; the header is kept.
 * `invert <in-topic> <out-topic>`
 * Build: cc -O2 -I sdk/c -o invert examples/desktop/invert.c */
#define _GNU_SOURCE
#define SERVESLOT_IMPLEMENTATION
#include "serveslot_plugin.h"

#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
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
    unsigned char *buf = malloc(in.record_size);
    if (!buf) return 1;
    printf("invert ready: %s -> %s\n", argv[1], argv[2]);
    fflush(stdout);
    for (;;) {
        int n = ssp_recv(&in, buf, in.record_size, -1);
        if (n <= 16) continue;
        for (int i = 16; i < n; i++) buf[i] = (unsigned char)(255 - buf[i]);
        if (ssp_send(&out, buf, (size_t)n) != 0) perror("invert: send");
    }
}
