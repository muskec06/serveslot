/* C relay plugin (faz-1/05). `relay <in-topic> <out-topic> <tag-index> <tag>`
 * forwards every record from <in-topic> to <out-topic>, writing byte <tag>
 * at <tag-index>. Records follow serveslot-stage's layout: seq u64 |
 * time u64 | tags[8] | body; the body is checked (every byte == seq as u8)
 * and bad records are counted on stderr.
 * Build: cc -O2 -I <edgeslot>/sdk/c -o relay relay.c
 * (edgeslot.h comes from the pinned Edgeslot rev: scripts/sdk_path.sh). */
#define _GNU_SOURCE
#define EDGESLOT_IMPLEMENTATION
#include "edgeslot.h"

#include <stdio.h>
#include <stdlib.h>

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "usage: relay <in-topic> <out-topic> <tag-index> <tag>\n");
        return 2;
    }
    setvbuf(stdout, NULL, _IOLBF, 0);
    int at = atoi(argv[3]), tag = (int)strtol(argv[4], NULL, 0);
    if (at < 16 || at >= 24) { fprintf(stderr, "relay: tag index must be 16..23\n"); return 2; }
    es_client c;
    if (es_init(&c) != 0) { perror("es_init"); return 1; }
    es_topic in, out;
    if (es_subscribe(&c, argv[1], &in) != 0) { perror("es_subscribe"); return 1; }
    if (es_publish(&c, argv[2], &out) != 0) { perror("es_publish"); return 1; }
    unsigned char *buf = malloc(in.record_size);
    if (!buf) return 1;
    printf("ready c relay %s: %s -> %s\n", c.name, argv[1], argv[2]);
    unsigned long long n = 0, bad = 0;
    for (;;) {
        int len = es_recv(&in, buf, in.record_size, -1);
        if (len < 0) { perror("es_recv"); return 1; }
        for (int i = 24; i < len; i++)
            if (buf[i] != buf[0]) { bad++; break; }
        buf[at] = (unsigned char)tag;
        if (es_send(&out, buf, (size_t)len) != 0) { perror("es_send"); return 1; }
        if (++n % 1000 == 0) printf("relayed %llu bad %llu lost %llu\n", n, bad, (unsigned long long)in.lost);
    }
}
