/* C ABI end to end (faz-1/05), driven by tests/embedded.rs.
 * usage: abi <slots_dir> <state_dir>; the slots run the gain relay
 * (app/frames -> fx/out, byte 20 += 50, exits 3 after 50 frames).
 * Prints "abi ok" and exits 0 when every check passes. */
#include "serveslot.h"

#include <stdio.h>
#include <string.h>

#define CHECK(c) do { if (!(c)) { fprintf(stderr, "abi.c:%d: %s (last error: %s)\n", \
    __LINE__, #c, serveslot_last_error()); return 1; } } while (0)

int main(int argc, char **argv) {
    CHECK(argc == 3);
    CHECK(serveslot_abi_version() == SERVESLOT_ABI_VERSION);
    CHECK(strlen(serveslot_version()) > 0);

    CHECK(serveslot_start("/nonexistent-serveslot-slots", argv[2]) == NULL);
    CHECK(strlen(serveslot_last_error()) > 0);
    CHECK(serveslot_start(NULL, NULL) == NULL);
    CHECK(strstr(serveslot_last_error(), "slots_dir") != NULL);

    serveslot_host *h = serveslot_start(argv[1], argv[2]);
    CHECK(h != NULL);
    CHECK(serveslot_publisher_open(h, "no/such") == NULL);
    CHECK(strstr(serveslot_last_error(), "no/such") != NULL);
    CHECK(serveslot_publisher_open(h, "fx/out") == NULL); /* the plugin publishes it */
    CHECK(strstr(serveslot_last_error(), "already has a publisher") != NULL);

    serveslot_publisher *p = serveslot_publisher_open(h, "app/frames");
    serveslot_subscriber *s = serveslot_subscriber_open(h, "fx/out");
    CHECK(p && s);
    unsigned char big[100000] = {0};
    CHECK(serveslot_publish(p, big, sizeof big) == -1); /* > record_size */
    CHECK(strlen(serveslot_last_error()) > 0);
    /* Zero copy (faz-9/05): one record written in place, the borrow calls
     * refuse to end or commit what was never lent. */
    uint8_t *slot = NULL;
    CHECK(serveslot_publish_commit(p) == -1);
    CHECK(serveslot_recv_end(s) == -1);
    CHECK(serveslot_publish_begin(p, 64, &slot) == 0 && slot != NULL);
    memset(slot, 100, 64);
    CHECK(serveslot_publish_commit(p) == 0);

    serveslot_event ev;
    int started = 0, exited = 0, restarted = 0, got = 0;
    unsigned char frame[64], buf[64];
    memset(frame, 100, sizeof frame);
    for (int i = 0; i < 4000 && !(restarted && got > 60); i++) {
        CHECK(serveslot_publish(p, frame, sizeof frame) == 0);
        ssize_t n = serveslot_recv(s, buf, sizeof buf, 5);
        CHECK(n >= 0);
        if (n > 0) { CHECK(n == 64 && buf[20] == 150); got++; }
        while (serveslot_next_event(h, &ev, 0) == 1) {
            CHECK(strcmp(ev.name, "relay") == 0);
            if (ev.kind == SERVESLOT_STARTED) {
                CHECK(ev.pid > 0);
                started++;
                if (ev.restarts > 0) restarted = 1;
            }
            if (ev.kind == SERVESLOT_EXITED) { CHECK(ev.exit_code == 3 && ev.signal == 0); exited++; }
        }
    }
    CHECK(started >= 2 && exited >= 1 && restarted && got > 60);
    printf("abi ok: started %d exited %d frames %d lost %llu version %s\n", started, exited, got,
           (unsigned long long)serveslot_lost(s), serveslot_version());
    serveslot_publisher_close(p);
    serveslot_subscriber_close(s);
    serveslot_stop(h);
    return 0;
}
