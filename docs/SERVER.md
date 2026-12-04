# Running hostslotd on a Linux server

Status: phase 0, pre-alpha. Linux x86_64 only.

## Install

```sh
cargo build --release -p hostslotd          # or a static build:
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --target x86_64-unknown-linux-gnu -p hostslotd
sudo install -m 755 target/release/hostslotd /usr/local/bin/
sudo install -m 644 packaging/hostslotd.service /etc/systemd/system/
sudo mkdir -p /var/lib/hostslot/slots
sudo systemctl daemon-reload && sudo systemctl enable --now hostslotd
```

Each plugin is a folder under `/var/lib/hostslot/slots/<name>/` with a
`slot.toml` (Edgeslot manifest format). Validate before starting:
`hostslotd check /var/lib/hostslot/slots`.

## What the unit does

- `Type=notify`: `systemctl start` returns once every plugin has been started
  (`READY=1`). `systemctl status hostslotd` shows `N/M plugins running`.
- `WatchdogSec=30`: hostslotd pings every 15 s; a hung runtime is restarted.
- `Delegate=yes`: on cgroup v2 each plugin gets its own group under the
  service (`memory.max`, `cpu.max` from its manifest). On cgroup v1 the
  runtime falls back to rlimits and says so in its log.
- `KillMode=mixed`: SIGTERM goes to hostslotd, which stops the plugins
  (grace period, then SIGKILL); systemd kills whatever is left.
- Plugins run as `nobody` with the default sandbox (Landlock, seccomp,
  private `/dev`, no network unless the manifest asks).

## Logs

- Runtime messages (starts, exits, restarts): `journalctl -u hostslotd`.
- Plugin output, under the plugin's name: `journalctl -t <plugin>`.
  The same lines are kept in `/var/lib/hostslot/state/<plugin>/plugin.log`
  (rotated at 256 KiB, one previous file).

## Crashes

A plugin that exits non-zero is restarted alone with backoff; after 5
consecutive quick failures it is left stopped (`Failed`) and the others keep
running. Restart counts appear in the runtime log.

## Checked

`sudo python3 scripts/systemd_check.py` boots systemd 255 in a container and
checks readiness, watchdog, journald names, restarts, data flow and clean
stop (results/2026-12-04-x86-systemd-check.json). cgroup v2 delegation is not
yet checked there (the test machine runs cgroup v1).
