/* Hostslot embedded mode: C ABI draft (crates/hostslot/src/ffi.rs).
 * Link with libhostslot (cdylib or staticlib). Linux x86_64 only for now.
 * Returns: 0 or a length on success, -1 on error; NULL handles on error. */
#ifndef HOSTSLOT_H
#define HOSTSLOT_H
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

typedef struct Host hostslot_host;
typedef struct Publisher hostslot_publisher;
typedef struct Subscriber hostslot_subscriber;

enum { HOSTSLOT_STARTED = 1, HOSTSLOT_EXITED = 2, HOSTSLOT_FAILED = 3, HOSTSLOT_DONE = 4 };

hostslot_host *hostslot_start(const char *slots_dir, const char *state_dir);
void hostslot_stop(hostslot_host *host);

hostslot_publisher *hostslot_publisher_open(const hostslot_host *host, const char *topic);
int hostslot_publish(hostslot_publisher *p, const uint8_t *data, size_t len);
void hostslot_publisher_close(hostslot_publisher *p);

hostslot_subscriber *hostslot_subscriber_open(const hostslot_host *host, const char *topic);
ssize_t hostslot_recv(hostslot_subscriber *s, uint8_t *buf, size_t cap, uint32_t timeout_ms);
void hostslot_subscriber_close(hostslot_subscriber *s);

int hostslot_next_event(const hostslot_host *host, char *name, size_t name_cap, int *kind, int *restarts);

#endif
