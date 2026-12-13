/* SPDX-License-Identifier: AGPL-3.0-only
 * Copyright (C) 2026 muskec06 (https://github.com/muskec06/serveslot) */
/* Serveslot embedded mode: C ABI, version 1 (crates/serveslot/src/ffi.rs).
 * Link with libserveslot (cdylib or staticlib). Linux x86_64 only for now.
 *
 * Returns: 0 or a length on success, -1 (or NULL) on error; then
 * serveslot_last_error() describes the error of the calling thread.
 * Check serveslot_abi_version() == SERVESLOT_ABI_VERSION at start-up.
 *
 *   serveslot_host *h = serveslot_start("slots", NULL);
 *   if (!h) fprintf(stderr, "%s\n", serveslot_last_error());
 *   serveslot_publisher *p = serveslot_publisher_open(h, "app/frames");
 *   serveslot_publish(p, frame, sizeof frame);
 *   serveslot_event ev;
 *   while (serveslot_next_event(h, &ev, 0) == 1) ...  // plugin restarts
 *   serveslot_install(h, "fx-1.2.slot", "keys");       // while running
 *   serveslot_stop(h);
 *
 * Plugins die with the application, also when it is killed.
 */
#ifndef SERVESLOT_H
#define SERVESLOT_H
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

#define SERVESLOT_ABI_VERSION 1u
#define SERVESLOT_NAME_MAX 128
#define SERVESLOT_REASON_MAX 256

typedef struct Host serveslot_host;
typedef struct Publisher serveslot_publisher;
typedef struct Subscriber serveslot_subscriber;

enum { SERVESLOT_STARTED = 1, SERVESLOT_EXITED = 2, SERVESLOT_FAILED = 3, SERVESLOT_DONE = 4 };

/* Fields that do not apply to kind are 0; exit_code is -1 unless the
 * process exited with a code. */
typedef struct {
    int kind;
    int restarts;   /* STARTED, EXITED */
    int pid;        /* STARTED */
    int exit_code;  /* EXITED with a code, DONE (0) */
    int signal;     /* EXITED by a signal */
    int oom;        /* EXITED: killed for its memory limit */
    char name[SERVESLOT_NAME_MAX];
    char reason[SERVESLOT_REASON_MAX]; /* FAILED */
} serveslot_event;

uint32_t serveslot_abi_version(void);
const char *serveslot_version(void);
/* Valid until the next Serveslot call on this thread; "" if none. */
const char *serveslot_last_error(void);

/* state_dir may be NULL (a temp folder). */
serveslot_host *serveslot_start(const char *slots_dir, const char *state_dir);
/* Like serveslot_start; lossless_topics (NULL or NULL-terminated) are topics
 * the application publishes losslessly: a publish waits for every plugin
 * reader. The application's first subscriber of any lossless topic is
 * lossless too (the plugin publisher waits for it); a second is refused. */
serveslot_host *serveslot_start_lossless(const char *slots_dir, const char *state_dir,
                                         const char *const *lossless_topics);
void serveslot_stop(serveslot_host *host);

/* One publisher per topic: refused if a plugin or an earlier call publishes it. */
serveslot_publisher *serveslot_publisher_open(const serveslot_host *host, const char *topic);
/* 0; 1 when a lossless topic stayed full for the timeout (nothing written); -1. */
int serveslot_publish(serveslot_publisher *p, const uint8_t *data, size_t len);
/* Zero copy: lends the next ring slot for len bytes, written in place through
 * *ptr (stale bytes until written), published by serveslot_publish_commit or
 * dropped by serveslot_publish_abort. 0; 1 when a lossless topic stayed full
 * for the timeout (nothing lent); -1 (also while a slot is lent). *ptr is
 * valid until commit, abort or close. */
int serveslot_publish_begin(serveslot_publisher *p, size_t len, uint8_t **ptr);
int serveslot_publish_commit(serveslot_publisher *p);
void serveslot_publish_abort(serveslot_publisher *p);
/* Wait for room on a lossless topic: timeout_ms, UINT32_MAX = forever (default). */
int serveslot_publisher_set_timeout(serveslot_publisher *p, uint32_t timeout_ms);
void serveslot_publisher_close(serveslot_publisher *p);

serveslot_subscriber *serveslot_subscriber_open(const serveslot_host *host, const char *topic);
/* Record length, 0 after timeout_ms without a record, -1 on error. */
ssize_t serveslot_recv(serveslot_subscriber *s, uint8_t *buf, size_t cap, uint32_t timeout_ms);
/* Zero copy: lends the next record in place (*ptr, *len) until
 * serveslot_recv_end. 1; 0 after timeout_ms without a record; -1 (also while
 * a record is lent). The bytes are shared memory the publishing plugin can
 * write: copy what you validate. */
int serveslot_recv_begin(serveslot_subscriber *s, const uint8_t **ptr, size_t *len, uint32_t timeout_ms);
/* 1 if the lent record stayed intact, 0 if overwritten meanwhile (counted in
 * serveslot_lost), -1 if none is lent. */
int serveslot_recv_end(serveslot_subscriber *s);
/* Records overwritten before this subscriber read them. */
uint64_t serveslot_lost(const serveslot_subscriber *s);
void serveslot_subscriber_close(serveslot_subscriber *s);

/* Waits up to timeout_ms (0: no wait); 1 with ev filled, 0 none, -1 error. */
int serveslot_next_event(const serveslot_host *host, serveslot_event *ev, uint32_t timeout_ms);

enum {
    SERVESLOT_RUNNING = 1, SERVESLOT_BACKOFF = 2, SERVESLOT_STATE_FAILED = 3,
    SERVESLOT_STATE_DONE = 4, SERVESLOT_STOPPED = 5
};

typedef struct {
    int state;
    int pid;        /* RUNNING */
    int restarts;
    char name[SERVESLOT_NAME_MAX];
    char reason[SERVESLOT_REASON_MAX]; /* STATE_FAILED */
} serveslot_status;

/* Fills up to cap entries; returns the number of plugins (> cap: call again
 * with more room), -1 on error. out may be NULL when cap is 0. */
ssize_t serveslot_status_get(const serveslot_host *host, serveslot_status *out, size_t cap);

/* Verifies a signed package (.slot) against the *.pub keys in trust_dir,
 * installs it into the slots folder and starts it (a new version of a
 * running plugin replaces it, rolled back if it keeps failing).
 * 0 once the plugin runs, -1 on error. */
int serveslot_install(const serveslot_host *host, const char *package, const char *trust_dir);
/* Stops the plugin and deletes its installed slot; 0 or -1. */
int serveslot_remove(const serveslot_host *host, const char *name);

#endif
