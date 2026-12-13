# Embedding Serveslot in an application

The `serveslot` crate runs the plugin host inside your process: plugins are
still separate, sandboxed processes started from a slots folder; the
supervisor runs on a background thread; your application publishes to
topics its plugins subscribe to, reads topics they publish and receives
crash/restart events. A crashing plugin is restarted alone; the
application keeps running.

## Rust

```rust
let host = serveslot::Host::builder("plugins/")
    .state_dir("/tmp/app-state")       // logs and runtime files; default: a temp folder
    .start()?;
let mut frames = host.publisher("app/frames")?; // refused if a plugin publishes it
let mut out = host.subscriber("fx/out")?;
frames.send(&frame)?;
let mut buf = vec![0u8; 4096];
if let Some(n) = out.recv_timeout(&mut buf, std::time::Duration::from_millis(20)) {
    // buf[..n] is the plugin's record
}
while let Ok(ev) = host.events().try_recv() {
    // Event::Started { name, pid, restarts } | Exited { name, exit, restarts }
    // | Failed { name, reason } | Done { name }
}
host.stop(); // also on drop
```

### Large records without copies

`Publisher::loan(len)` lends the next ring slot to write in place
(`commit()` publishes it; dropping the loan publishes nothing) and
`Subscriber::borrow_timeout(t)` lends the next record where it lies until
the borrow is dropped (`intact()`: not overwritten meanwhile, for lossy
topics). On lossless topics a 1 MiB frame then goes application → plugin →
application without a copy (test `application_and_plugin_move_big_records_by_loan`).
The demo relay reads with `recv_with` and writes with `loan`: in place on a
lossless input; on a lossy one `recv_with` copies the frame out and checks it
first, so a slow reader forwards whole frames instead of dropping torn ones.
In the application:

```rust
let mut slot = frames.loan(frame_len)?;
render_into(&mut slot);           // write straight into shared memory
slot.commit();
if let Some(rec) = out.borrow_timeout(std::time::Duration::from_millis(20)) {
    show(&rec);                   // read where it lies; released on drop
}
```

### Installing and removing plugins while the application runs

```rust
let trust = serveslot::Trust::from_dir(std::path::Path::new("keys/"))?; // *.pub
let installed = host.install(std::path::Path::new("fx-1.2.slot"), &trust)?;
for s in host.status() {
    // s.name, s.state (Running { pid } | Backoff | Failed(reason) | Done | Stopped), s.restarts
}
host.remove("fx")?;
```

`install` verifies the package's signature against the trusted keys
before anything is written, unpacks it into the slots folder (the same
layout as `serveslotd install`, docs/PACKAGE.md) and returns once the
plugin runs. A new version of a running plugin replaces it on probation
and is rolled back if it keeps failing; the other plugins are not
restarted. Topics the new plugin declares are created on the spot and can
be opened with `publisher`/`subscriber` right after. `remove` stops the
plugin and deletes its slot; its state folder stays. An install cut short
(the application was killed) is completed or undone at the next start.
Topics outlive a removed plugin, and a host hands out one publisher per
topic: keep the `Publisher` you opened and reuse it when the plugin is
installed again (`serveslot-demo-soak` does this every minute;
`scripts/embedded_soak.py` runs it for 30 minutes in CI).

Plugins die with the application, also when it is killed (`SIGKILL`):
each gets the parent-death signal of the host thread. Processes a plugin
starts itself are not covered on Linux without cgroups; run the
application in its own systemd scope (desktop sessions do) to stop them
too.

`Host::builder(..).config(cfg)` takes the `serveslot-core` supervisor `Config`
(backoff, restart limits, cgroups, user, and `line_sink`: a
`serveslot_core::logfile::LineSink` that receives every plugin output line
with the plugin's name, next to the file log). A working example with a plugin
that crashes on purpose: `crates/serveslot/src/bin/serveslot-demo-frames.rs`.

<!-- doc-check expect="app_alive": true -->
```sh
serveslot-demo-frames --frames 2000 --fps 1000 --crash-after 500 --out frames.json >/dev/null
cat frames.json
```

### Lossless topics: back-pressure instead of overwriting

Rings are lossy by default: a slow reader misses old records. A topic is
lossless when its publisher says so: a plugin with `lossless = true` in its
`[[publish]]` entry, or the application with `Host::builder(..)
.lossless("app/in")` for a topic it publishes. A send on a lossless topic
waits until every reader has read the slot it would overwrite;
`Publisher::set_send_timeout` bounds that wait (`ErrorKind::TimedOut`,
nothing written), so the application can drop work at the source instead
of in the middle of a chain.

The application's first `Host::subscriber` of a lossless topic is a
lossless reader as well (`Subscriber::is_lossless`): the publishing plugin
waits for it. A second reader of that topic is refused until the first is
dropped; an unused slot holds nobody back. Plugins written with the Rust,
C or Python SDK read and write lossless topics.

## C (and anything with a C FFI)

`crates/serveslot/include/serveslot.h`, ABI version 1. The library is
built as `target/release/libserveslot.so` and `libserveslot.a` by
`cargo build --release`. Every call returns 0 / a length / a handle on
success and -1 / NULL on error, with `serveslot_last_error()` describing
the error on the calling thread. Events come as a `serveslot_event`
(kind, pid, exit code, signal, OOM flag, restarts, name, reason).

`examples/embedding/app.c` starts a host, sends frames to a filter plugin
and prints what comes back and the plugin events:

<!-- doc-check os=unix expect=sent 200 received [1-9][0-9]* -->
```sh
mkdir -p slots/relay && chmod 755 . slots
printf 'name = "relay"\nversion = "1"\nexec = "%s"\nargs = ["app/frames", "fx/out", "0"]\n\n[[subscribe]]\ntopic = "app/frames"\nrecord_size = 64\n\n[[publish]]\ntopic = "fx/out"\nrecord_size = 64\n' \
  "$(command -v serveslot-demo-relay)" > slots/relay/slot.toml
cc -O2 -Wall -I crates/serveslot/include -o app examples/embedding/app.c \
  -L target/release -Wl,-rpath,"$(cd target/release && pwd)" -lserveslot
./app slots
```

`serveslot_install(h, package, trust_dir)`, `serveslot_remove(h, name)` and
`serveslot_status_get(h, out, cap)` do the same as the Rust calls above
(`serveslot_status`: state, pid, restarts, name, reason). With a package
and a folder of trusted keys, `app` also installs the package while it runs,
prints every plugin's state and removes it again:

<!-- doc-check os=unix expect=installed and removed extra, 1 plugin\(s\) left -->
```sh
mkdir -p slots/relay pkg keys && chmod 755 . slots
printf 'name = "relay"\nversion = "1"\nexec = "%s"\nargs = ["app/frames", "fx/out", "0"]\n\n[[subscribe]]\ntopic = "app/frames"\nrecord_size = 64\n\n[[publish]]\ntopic = "fx/out"\nrecord_size = 64\n' \
  "$(command -v serveslot-demo-relay)" > slots/relay/slot.toml
printf 'name = "extra"\nversion = "1"\nexec = "serveslot-demo-relay"\nargs = ["extra/in", "extra/out", "0"]\n\n[[subscribe]]\ntopic = "extra/in"\nrecord_size = 64\n\n[[publish]]\ntopic = "extra/out"\nrecord_size = 64\n' > pkg/slot.toml
serveslotd keygen keys/app >/dev/null && mv keys/app.key .
serveslotd pack pkg -o extra.slot --bin "$(command -v serveslot-demo-relay)" --sign app.key >/dev/null
cc -O2 -Wall -I crates/serveslot/include -o app examples/embedding/app.c \
  -L target/release -Wl,-rpath,"$(cd target/release && pwd)" -lserveslot
./app slots extra.slot keys
```

Lossless topics (above): `serveslot_start_lossless(slots, state, topics)`
takes a NULL-terminated list of the application's lossless topics;
`serveslot_publisher_set_timeout(p, ms)` bounds the wait (`UINT32_MAX`:
forever, the default) and `serveslot_publish` then returns 1 when the
chain stayed full.

Without copies: `serveslot_publish_begin(p, len, &ptr)` lends the next
slot (0; 1 when a lossless topic stayed full; write `len` bytes at `ptr`),
`serveslot_publish_commit(p)` publishes it and `serveslot_publish_abort(p)`
drops it; `serveslot_recv_begin(s, &ptr, &len, timeout_ms)` lends the next
record (1; 0 on timeout) until `serveslot_recv_end(s)`, which returns 1 if
it stayed intact. One loan per handle at a time; a lent pointer is valid
only until its commit, abort or end.

Check `serveslot_abi_version() == SERVESLOT_ABI_VERSION` at start-up; the
number changes with any incompatible change of the functions or the event
struct; new functions (install, remove, status, lossless, the zero-copy calls) keep it. Linux x86_64 is the only platform built so far.

## Desktop demo

`examples/desktop/app.py` is a Tk window (Python, through the C ABI with
ctypes) that streams 320x240 grey frames through three plugins in three
languages: `invert.c` (C), `posterize.py` (Python), `serveslot-demo-relay`
(Rust). Each plugin has a *Crash* button (SIGABRT): the window stays up,
a banner (and `notify-send`, when present) says what happened, and the
plugin is back after its restart backoff.

```sh
cargo build --release -p serveslot
cc -O2 -I sdk/c -o /tmp/invert examples/desktop/invert.c
python3 examples/desktop/app.py --lib target/release/libserveslot.so \
    --invert /tmp/invert --gain target/release/serveslot-demo-relay
```

`scripts/desktop_demo_check.py` runs it under Xvfb in CI and crashes each
plugin in turn (needs `xvfb` and `python3-tk`).
