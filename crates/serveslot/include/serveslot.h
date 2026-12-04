/* Serveslot embedded mode: C ABI draft (crates/serveslot/src/ffi.rs).
 * Link with libserveslot (cdylib or staticlib). Linux x86_64 only for now.
 * Returns: 0 or a length on success, -1 on error; NULL handles on error. */
#ifndef SERVESLOT_H
#define SERVESLOT_H
#include <stddef.h>
#include <stdint.h>
#include <sys/types.h>

typedef struct Host serveslot_host;
typedef struct Publisher serveslot_publisher;
typedef struct Subscriber serveslot_subscriber;

enum { SERVESLOT_STARTED = 1, SERVESLOT_EXITED = 2, SERVESLOT_FAILED = 3, SERVESLOT_DONE = 4 };

serveslot_host *serveslot_start(const char *slots_dir, const char *state_dir);
void serveslot_stop(serveslot_host *host);

serveslot_publisher *serveslot_publisher_open(const serveslot_host *host, const char *topic);
int serveslot_publish(serveslot_publisher *p, const uint8_t *data, size_t len);
void serveslot_publisher_close(serveslot_publisher *p);

serveslot_subscriber *serveslot_subscriber_open(const serveslot_host *host, const char *topic);
ssize_t serveslot_recv(serveslot_subscriber *s, uint8_t *buf, size_t cap, uint32_t timeout_ms);
void serveslot_subscriber_close(serveslot_subscriber *s);

int serveslot_next_event(const serveslot_host *host, char *name, size_t name_cap, int *kind, int *restarts);

#endif
