# Hostslot

**Status: planning / pre-alpha. Not released, no license yet.**

Hostslot runs plugins as separate native processes on Linux servers and
desktops, hands them only the resources their manifest lists (as file
descriptors), and lets them exchange data through shared memory without
copying. A plugin that crashes is restarted alone; an application that
embeds Hostslot keeps running. Packages are signed and a bad version is
rolled back automatically.

It is the server and desktop counterpart of
[Edgeslot](https://github.com/muskec06/edgeslot), the runtime for small
Linux boards, and builds on Edgeslot's core crates.

Phase 0 measures whether the zero-copy path and native speed actually beat
the usual choices (Unix sockets, gRPC plugins, WebAssembly, containers) for
large records. Until those numbers are in `results/`, this README makes no
performance claims.

Build and check (once the workspace exists, see docs/STATUS.md):

```sh
bash scripts/check.sh
```

Project plan and decisions (Turkish): `docs/PROJECT.md`, `docs/STATUS.md`,
`docs/DECISIONS.md`.
