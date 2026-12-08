/* Minimal C application embedding Serveslot (docs/EMBEDDING.md).
 * usage: app <slots-dir> [<package.slot> <trusted-keys-dir>]; the slots run
 * a filter plugin reading app/frames and publishing fx/out (e.g.
 * serveslot-demo-relay). Sends 200 frames, prints what comes back and the
 * plugin events. With a package: installs it while running, prints the
 * plugins' state, then removes it.
 * Build: cc -O2 -I crates/serveslot/include -o app examples/embedding/app.c \
 *          -L target/release -Wl,-rpath,$PWD/target/release -lserveslot */
#include "serveslot.h"

#include <stdio.h>
#include <string.h>

int main(int argc, char **argv) {
    if (argc != 2 && argc != 4) {
        fprintf(stderr, "usage: app <slots-dir> [<package.slot> <trusted-keys-dir>]\n");
        return 2;
    }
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

    if (argc == 4) {
        if (serveslot_install(h, argv[2], argv[3]) != 0) {
            fprintf(stderr, "install: %s\n", serveslot_last_error());
            return 1;
        }
        serveslot_status st[16];
        ssize_t n = serveslot_status_get(h, st, 16);
        for (ssize_t i = 0; i < n && i < 16; i++)
            printf("plugin %s state %d pid %d restarts %d\n", st[i].name, st[i].state, st[i].pid,
                   st[i].restarts);
        const char *name = n > 1 ? st[n - 1].name : "";
        if (serveslot_remove(h, name) != 0) {
            fprintf(stderr, "remove: %s\n", serveslot_last_error());
            return 1;
        }
        printf("installed and removed %s, %zd plugin(s) left\n", name, serveslot_status_get(h, NULL, 0));
    }
    serveslot_publisher_close(out);
    serveslot_subscriber_close(in);
    serveslot_stop(h);
    return received > 0 ? 0 : 1;
}
