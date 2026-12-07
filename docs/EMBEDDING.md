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

Check `serveslot_abi_version() == SERVESLOT_ABI_VERSION` at start-up; the
number changes with any incompatible change of the functions or the event
struct. Linux x86_64 is the only platform built so far.
