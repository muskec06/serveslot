# Serveslot plugin protocol (version 5)

Enough to write a plugin in any language. Reference implementations:
`crates/serveslot-sdk` (Rust), `sdk/c/serveslot_plugin.h`, `sdk/python/serveslot_plugin.py`.

## Start-up
A plugin is any executable. The runtime starts it with a clean environment:
`SERVESLOT_CONTROL_FD` (an inherited `AF_UNIX SOCK_SEQPACKET` socket),
`SERVESLOT_PLUGIN` (its name), `HOME` and `TMPDIR` (its writable work dir,
also the cwd), `PATH`. stdout/stderr go to the plugin's log.

## Messages
One message per packet; file descriptors travel as `SCM_RIGHTS`. Layout:
`u32 length-of-rest, u8 tag, fields`, little-endian. `str` = `u16 n` + n
bytes UTF-8; `u32s` = `u16 n` + n × u32. At most 4096 bytes.

| Tag | Name | Fields | fds | Direction |
|---|---|---|---|---|
| 1 | Hello | u32 version (5; 3 and 4 still served) | – | plugin → runtime, first |
| 2 | Welcome | u32 version, str name, u16 devices | – | reply to Hello |
| 6 | Device | u8 kind (0 serial, 1 i2c, 2 gpio), u8 backend (0 kernel, 1 fake), str name, u32s items | 1 | follows Welcome, `devices` times |
| 3 | Open | u8 kind (0 publish, 1 subscribe), str topic | – | plugin → runtime |
| 4 | Granted | u8 kind, str topic, u32 record_size, u32 capacity, u64 ring_len, u64 signal_len, [u32 flags, u32 cursor] | 2 + cursor pages: ring, signal, then pages | reply to Open |
| 7 | Connect | str "host:port" | – | plugin → runtime |
| 8 | Connected | str addr | 1: TCP socket | reply to Connect |
| 5 | Error | u16 code, str message | – | reply to anything refused |

Version 3 and 4 plugins get the same messages without the bracketed
`Granted` fields and read every topic lossy. Version 5: `flags` bit 0 =
lossless; `cursor` = the subscriber's cursor slot, or `0xffffffff`
(publishers, lossy topics, a second subscription of the same plugin).
Cursor pages follow the signal page (D-088): a lossless publisher gets one
read-only page per subscriber slot, in slot order; a subscriber with a
cursor gets its own page, writable; nobody else gets any. At most 64 per
topic, so at most 68 fds per message. Welcome echoes the plugin's version.

Error codes: 1 bad message, 2 version mismatch, 3 not permitted (not in
the manifest), 4 unknown topic, 5 internal, 6 connect failed.
Device names: the serial path, `i2c-<bus>`, the gpio chip. Items: I2C
addresses or GPIO line offsets. Serial fds are configured ttys; i2c fds are
`/dev/i2c-N`; gpio fds are a gpio-cdev v2 line request.

## Topic memory
`ring` (read-only for subscribers), `signal` (read-write) and the cursor
pages are memfds; map `ring_len`, `signal_len` and 64 bytes. Trust sizes
from `Granted` only.

Ring: header of 128 bytes (`u32 magic "ESLR" = 0x45534c52, u32 layout 2,
u32 record_size, u32 capacity` at 0; `u64 write_seq` at 64), then
`capacity` slots of `stride = roundup(16 + record_size, 64)` bytes.
Record `seq` lives at `128 + (seq % capacity) * stride`:
`u64 stamp` at 0, `u32 len` at 8, data at 16.

Signal page: `u32 notify` at 0 (futex word), `u32 waiters` at 4,
`u32 release` at 8 (futex word), `u32 publisher waiting` at 12,
`u32 joins` at 16. Every reader can write these words, so they are hints:
a forged value may cost a wake-up, never a record. Readers therefore sleep
at most a few seconds at a time (the reference SDKs: 5 ms after a missed
wake-up, doubling to 4 s while quiet).

Cursor page: `u64 cursor` at 0 (`next + 1` of its lossless subscriber,
0 = free).

### Publishing (one publisher per topic)
1. `seq = write_seq`; slot = slot of `seq`.
2. `stamp = 2*seq+1`; release fence; write `len` and data;
   `stamp = 2*seq+2` (release).
3. `write_seq = seq+1`; `notify += 1` (atomic);
   if `waiters > 0`: `FUTEX_WAKE(notify, INT_MAX)` (shared, not PRIVATE).

### Subscribing
Start with `next = write_seq` (only new records). To read:
1. `w = write_seq` (acquire). If `next >= w`: nothing new.
2. If `w - next > capacity`: `lost += w - capacity - next; next = w - capacity`.
3. Read `stamp` (acquire). If `!= 2*next+2`: overwritten, `lost++`,
   `next++`, retry. Copy `len` (clamp to record_size) and data; acquire
   fence; re-read `stamp`; if changed: `lost++`, `next++`, retry.
4. Otherwise deliver and `next++`.

To wait: `seen = notify`; try to read; if nothing, `waiters += 1`
(atomic), re-check `write_seq`, `FUTEX_WAIT(notify, seen, timeout)`,
`waiters -= 1`. A wake-up is only a hint: always re-check.

### Lossless topics
The publisher may write `seq` only when `seq < min(cursor[i] - 1) +
capacity` over the non-zero cursors of its cursor pages. It may
cache that limit while `joins` is unchanged. To wait: `pwaiting += 1`,
`seen = release`, re-scan, `FUTEX_WAIT(release, seen, timeout)`,
`pwaiting -= 1`.

A subscriber with a cursor joins with `cursor = write_seq + 1`,
`joins += 1`, then `next = write_seq`, `cursor = next + 1`. After each
record (read or skipped) it stores `cursor = next + 1`. Then, if
`pwaiting > 0`, it does `release += 1` and `FUTEX_WAKE(release, INT_MAX)`.
Until it advances the cursor, the slot stays unwritten, so the subscriber
may read it in place. It still checks the stamp afterwards. On exit it
stores `cursor = 0`; the runtime also clears the cursor when the plugin
exits, and restarts a subscriber whose cursor holds back a full ring for
10 s (`lossless_stall`). All of these accesses are sequentially consistent atomics.
