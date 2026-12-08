# Running serveslotd on a Linux server

Linux x86_64 and aarch64. Installing from a package, step by step: `docs/INSTALL.md`.

## Install

From a package (x86_64 or aarch64; glibc 2.36 or newer: Debian 12+,
Ubuntu 23.04+, Fedora 37+, RHEL/Alma/Rocky 10). Check the download first;
`verify-sums` needs a `serveslotd` you already trust and the release's
public key, otherwise `sha256sum -c --ignore-missing` checks the hashes only:

```sh
serveslotd verify-sums SHA256SUMS-linux-x86_64 --trust <dir with the release .pub>
sudo apt install ./serveslot_<version>_amd64.deb        # Debian, Ubuntu
sudo dnf install ./serveslot-<version>-1.x86_64.rpm     # Fedora, RHEL family
sudo systemctl enable --now serveslotd                   # not started by the package
```

`apt purge serveslot` also deletes `/var/lib/serveslot` and `/etc/serveslot`;
`apt remove` and `dnf remove` keep them.

From source:

```sh
cargo build --release -p serveslotd          # or a static build:
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --target x86_64-unknown-linux-gnu -p serveslotd
sudo install -m 755 target/release/serveslotd /usr/local/bin/
sudo install -m 644 packaging/serveslotd.service /etc/systemd/system/
sudo mkdir -p /var/lib/serveslot/slots
sudo systemctl daemon-reload && sudo systemctl enable --now serveslotd
```

Each plugin is a folder under `/var/lib/serveslot/slots/<name>/` with a
`slot.toml` (`docs/MANIFEST.md`). Validate before starting:
`serveslotd check /var/lib/serveslot/slots`.

## What the unit does

- `Type=notify`: `systemctl start` returns once every plugin has been started
  (`READY=1`). `systemctl status serveslotd` shows `N/M plugins running`.
- `WatchdogSec=30`: serveslotd pings every 15 s; a hung runtime is restarted.
- `Delegate=yes`: on cgroup v2 each plugin gets its own group under the
  service (`memory.max`, `cpu.max` from its manifest). On cgroup v1 the
  runtime falls back to rlimits and says so in its log.
- `KillMode=mixed`: SIGTERM goes to serveslotd, which stops the plugins
  (grace period, then SIGKILL); systemd kills whatever is left.
- Plugins run as `nobody` with the default sandbox (Landlock, seccomp,
  private `/dev`, no network unless the manifest asks).

## Logs

- Runtime messages (starts, exits, restarts): `journalctl -u serveslotd`.
- Plugin output, under the plugin's name: `journalctl -t <plugin>`, line by
  line as it is written (also the first lines of a plugin added later).
  The same lines are kept in `/var/lib/serveslot/state/<plugin>/plugin.log`
  (rotated at 256 KiB, one previous file).

## Crashes

A plugin that exits non-zero is restarted alone with backoff; after 5
consecutive quick failures it is left stopped (`Failed`) and the others keep
running. Restart counts appear in the runtime log.

## Status and metrics

`sudo serveslotd status` asks the running serveslotd over a local socket
(`/var/lib/serveslot/state/serveslotd.sock`, mode 0600: root or the user it
runs as; no network port is opened):

```
serveslotd 0.1.0 (pid 812, up 2h14m)

PLUGIN   STATE          PID  RESTARTS    UPTIME  LAST EXIT
source   running        901         0    2h14m  -
sink     running       1377         3    41m07s  signal 9

TOPIC       FLOW         PUBLISHED  BACKLOG
demo/count  lossless       8040312  sink=2
```

`--json` prints the same as one JSON object: `version`, `pid`, `uptime_s`,
`plugins[]` (`name`, `state`: running|backoff|done|failed|stopped, `reason`,
`pid`, `restarts`, `uptime_s`, `last_exit`) and `topics[]` (`name`,
`record_size`, `capacity`, `lossless`, `published`, `backlog`: subscriber →
unread records). Use `--state-dir` if serveslotd runs with another one.

For Prometheus, add `--metrics-file` to the unit's `ExecStart`, pointing
into node_exporter's textfile collector folder, e.g.
`--metrics-file /var/lib/node_exporter/textfile_collector/serveslot.prom`.
The file is rewritten atomically every 2 s with `serveslot_build_info`,
`serveslot_uptime_seconds`, `serveslot_plugin_up`, `serveslot_plugin_state`,
`serveslot_plugin_restarts_total`, `serveslot_plugin_uptime_seconds`,
`serveslot_topic_published_total` and `serveslot_topic_backlog_records`.

Counts start at zero when serveslotd starts. Records a lossy subscriber
skipped are counted by the subscriber itself (`Subscriber::lost`); the
runtime does not see them. Cost: +0.02 % of one CPU with the metrics file
and one status query a second (Xeon @2.30GHz VM;
results/2026-12-08-x86-gozlem-yuku.json).

## Packages and rollback

Plugins can be shipped as signed `.slot` packages (format and guarantees:
docs/PACKAGE.md). The service watches `/var/lib/serveslot/slots`,
where `install` puts them:

```sh
serveslotd keygen release                      # release.key (private), release.pub
sudo cp release.pub /etc/serveslot/trusted/    # on every server
serveslotd pack meter/ -o meter.slot --bin target/release/meter --sign release.key
sudo serveslotd install meter.slot             # verified, unpacked, current -> new version
```

The running daemon switches only that plugin to the new version within a
second. A version that crashes during probation (`[health] stable_seconds`,
default 30) is rolled back to the previous one; the outcome is in
`/var/lib/serveslot/slots/<name>/update.json`. Packages signed by an
untrusted key are refused.

`sudo serveslotd uninstall meter` marks the slot; within a second the
running daemon stops the plugin, cleans up its sandbox (on Windows the
AppContainer profile and the ACL entries it was granted) and deletes
`/var/lib/serveslot/slots/meter`. Its state folder (log, work folder) stays.

serveslotd itself can be installed and updated the same way, into its own
root, with the unit started from that root's `current` link:

```sh
sudo serveslotd install serveslotd.slot --root /var/lib/serveslot/runtime   # slot.toml: name = "serveslotd"
sudo mkdir -p /etc/systemd/system/serveslotd.service.d
sudo cp packaging/serveslotd-runtime.conf /etc/systemd/system/serveslotd.service.d/runtime.conf
sudo systemctl daemon-reload && sudo systemctl restart serveslotd
```

A newer runtime installed there replaces the running one in place (same
pid, plugins restarted, about 30 ms gap); one that dies during its trial
is rolled back on systemd's next start. Details: docs/PACKAGE.md
"Updating the runtime".

## Checked

`sudo python3 scripts/systemd_check.py` boots systemd 255 in a container and
checks readiness, watchdog, journald names, restarts, data flow, signed
install, rollback of a crashing version, clean stop, and the runtime's own
update and rollback (results/2026-12-05-x86-systemd-check.json). That machine runs cgroup v1.

`sudo python3 scripts/cgroup_v2_check.py` boots Debian 13 (systemd 257,
cgroup v2 only) in qemu and checks delegation: each plugin gets
`serveslotd.service/slot-<name>` with `memory.max` / `cpu.max` from its
manifest, a busy plugin is held at its CPU share (20.3 % for 20 %), a plugin
over its memory limit is OOM-killed and restarted alone while the others
keep their pid, and stopping the service removes the plugin groups
(results/2026-12-05-x86-cgroup-v2.json; emulated CPU, so no timings).

## macOS (launchd)

`packaging/com.serveslot.serveslotd.plist` runs serveslotd as a
LaunchDaemon:

    sudo cp target/release/serveslotd /usr/local/bin/
    sudo mkdir -p /usr/local/var/serveslot/slots /usr/local/var/log
    sudo cp packaging/com.serveslot.serveslotd.plist /Library/LaunchDaemons/
    sudo launchctl bootstrap system /Library/LaunchDaemons/com.serveslot.serveslotd.plist

- `KeepAlive` restarts serveslotd when it exits; `launchctl bootout
  system/com.serveslot.serveslotd` stops it (SIGTERM; serveslotd stops its
  plugins first).
- launchd has no readiness or watchdog protocol and no PDEATHSIG: when
  serveslotd is killed, its plugins keep running until the next serveslotd
  starts and stops them (it records each plugin's pid and start time in
  `<state>/<name>/pid`).
- serveslotd's own messages go to `/usr/local/var/log/serveslotd.log`; with
  `SERVESLOT_SYSLOG=1` (set in the plist) every plugin line also goes to the
  unified log: `log show --predicate 'process == "serveslotd"'`.
- Plugins run in a Seatbelt sandbox and the memory limit is enforced by
  the runtime (see MANIFEST.md).
- Packages install and roll back as on Linux (`serveslotd install x.slot
  --root /usr/local/var/serveslot/slots --trust <keys-folder>`). For the
  runtime to update itself, install its package with `--root
  /usr/local/var/serveslot/runtime` and use
  `packaging/com.serveslot.serveslotd-runtime.plist` instead: a new version
  is exec'd in place (same pid, launchd sees no restart), a version that
  dies during its trial is rolled back at the next start.
- `scripts/launchd_check.py` checks all of this on macOS.

## Windows (service)

`serveslotd service run <folder> [--state-dir <dir>]` is the entry point
the Service Control Manager starts (from a console it refuses and points
to `serveslotd run`). As an administrator:

    mkdir C:\ProgramData\Serveslot\slots
    copy target\release\serveslotd.exe "C:\Program Files\Serveslot\"
    sc.exe create serveslotd start= auto binPath= "\"C:\Program Files\Serveslot\serveslotd.exe\" service run C:\ProgramData\Serveslot\slots"
    sc.exe failure serveslotd reset= 60 actions= restart/1000/restart/1000/restart/1000
    sc.exe start serveslotd

Check a slots folder before starting the service (from Git Bash):

<!-- doc-check os=windows expect=slots ok -->
```sh
mkdir -p slots/beat
cp "$(command -v serveslot-stage)" slots/beat/
printf 'name = "beat"\nversion = "1"\nexec = "serveslot-stage.exe"\nargs = ["beat"]\n' > slots/beat/slot.toml
serveslotd check slots && echo "slots ok"    # errors are printed, one per line
```

- The failure actions restart serveslotd when it dies; `sc.exe stop
  serveslotd` stops its plugins first. Each plugin is in a job object that
  ends with the serveslotd process, so a killed serveslotd leaves no
  plugin behind.
- Every plugin line goes to the Application event log, source
  `Serveslot`, as `<plugin>: <line>` (outside the service with
  `SERVESLOT_EVENTLOG=1`); the runtime's own messages go there as source
  `serveslotd` and to `<state>\serveslotd.log`. Read them with
  `wevtutil qe Application "/q:*[System[Provider[@Name='Serveslot']]]" /f:text`.
  The sources are not registered, so Event Viewer adds a "description not
  found" note around each line.
- The state folder defaults to `C:\ProgramData\Serveslot\state`. Plugins
  run in AppContainers with job object limits (MANIFEST.md).
- Signed packages install and roll back as on Linux (`serveslotd install
  x.slot --root C:\ProgramData\Serveslot\slots --trust <keys-folder>`;
  default trust folder `C:\ProgramData\Serveslot\trusted`). The slot
  pointers `current` and `previous` are small files holding the version
  name instead of symbolic links. `serveslotd uninstall <name> --root ...`
  removes a plugin together with its AppContainer profile and ACL entries.
- The runtime updates itself when the service runs it from its own slot:
  install the runtime package with `--root C:\ProgramData\Serveslot\runtime`,
  add `--runtime-root C:\ProgramData\Serveslot\runtime` to the service's
  `binPath` and run `sc.exe failureflag serveslotd 1`. The service process
  is then a launcher: it runs `runtime\serveslotd\<current>\serveslotd.exe`
  as a child (ended with the launcher). A new version takes over without
  the SCM restarting the service (plugins are stopped and started again);
  a version that fails during its trial ends the service with an error,
  the failure actions start it again and the version is rolled back.
- `scripts/windows_service_check.py` checks this on Windows (17/17 on
  Windows Server 2025, results/2026-12-06-x86-windows-guncelleme.json).
