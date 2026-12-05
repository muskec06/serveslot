/* Minimal C application embedding Serveslot (docs/EMBEDDING.md).
 * usage: app <slots-dir>; the slots run a filter plugin reading app/frames
 * and publishing fx/out (e.g. serveslot-demo-relay). Sends 200 frames,
 * prints what comes back and the plugin events.
 * Build: cc -O2 -I crates/serveslot/include -o app examples/embedding/app.c \
 *          -L target/release -Wl,-rpath,$PWD/target/release -lserveslot */
#include "serveslot.h"

#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2) { fprintf(stderr, "usage: app <slots-dir>\n"); return 2; }
    if (serveslot_abi_version() != SERVESLOT_ABI_VERSION) {
        fprintf(stderr, "libserveslot ABI %u, header %u\n", serveslot_abi_version(), SERVESLOT_ABI_VERSION);
        return 1;
    }
    serveslot_host *h = serveslot_start(argv[1], NULL);
    if (!h) { fprintf(stderr, "start: %s\n", serveslot_last_error()); return 1; }
    serveslot_publisher *out = serveslot_publisher_open(h, "app/frames");
    serveslot_subscriber *in = serveslot_subscriber_open(h, "fx/out");
    if (!out || !in) { fprintf(stderr, "open: %s\n", serveslot_last_error()); return 1; }

    uint8_t frame[64], back[64];
    int received = 0;
    for (int i = 0; i < 200; i++) {
        memset(frame, i % 100, sizeof frame);
        serveslot_publish(out, frame, sizeof frame);
        if (serveslot_recv(in, back, sizeof back, 20) > 0) received++;
        serveslot_event ev;
        while (serveslot_next_event(h, &ev, 0) == 1)
            printf("event %s kind %d pid %d exit %d restarts %d\n", ev.name, ev.kind, ev.pid,
                   ev.exit_code, ev.restarts);
    }
    printf("sent 200 received %d lost %llu\n", received, (unsigned long long)serveslot_lost(in));
    serveslot_publisher_close(out);
    serveslot_subscriber_close(in);
    serveslot_stop(h);
    return received > 0 ? 0 : 1;
}
