# Security

## Reporting a vulnerability

Please report vulnerabilities privately through GitHub: on this
repository, **Security → Report a vulnerability**. Do not open a public
issue. Include the version (`serveslotd --version`), the kernel
(`uname -r`) and the steps or plugin that show the problem. You will get an
answer within 7 days; a fix and an advisory follow once it is confirmed.

Supported: the latest release and `main`. Until v1.0 there are no
long-term branches.

## What Serveslot defends

The full map of assets, attackers and trust boundaries, with the test
that covers each, is in [docs/THREAT_MODEL.md](docs/THREAT_MODEL.md).


A plugin is untrusted code. On Linux, run as root under systemd (the
packaged setup), each plugin:

- runs as user `nobody` with `no_new_privs` (set-uid programs give it
  nothing);
- sees only its own folder, its work dir and what its manifest declares
  (`needs.read`, `needs.write`) plus read-only system directories (Landlock);
- cannot use mount, namespaces, ptrace, process_vm_*, bpf, io_uring,
  perf events, kernel modules, kexec, reboot, keyrings, userfaultfd,
  chroot or clock setting (seccomp);
- has no network unless `needs.net` says so (seccomp, Landlock and its own
  empty network namespace), and only declared peers for `needs.connect`;
- gets a private `/dev` (null, zero, random, its own `/dev/shm`) and only
  the device nodes it declared;
- cannot signal, trace or read the memory, environment, files or sockets of
  another plugin or of serveslotd (Landlock domains, ABI 6+ scoping);
- is limited in memory, CPU share and processes (cgroup v2; a fork bomb
  stops at `limits.processes`, default 512);
- is restarted alone when it crashes; the others and serveslotd keep running.

Packages are verified (SHA-256 of every member, Ed25519 signatures by
trusted keys, regular files only, path, size and count limits) before
anything is written; parsers of manifests, packages, signatures and
control frames are fuzzed (`scripts/fuzz.sh`). A package older than the
installed version is refused, the runtime's own update included: an old
signed package cannot bring back a fixed hole. `serveslotd install
--allow-downgrade` goes back on purpose; automatic rollback of a failing
new version still returns to the previous one.

Install checks the new manifest on its own and against the installed
slots (duplicate names, two publishers of one topic) before it writes
anything; a slot that still fails at start is skipped with a warning and
the others run. Each member is hashed against the signed sums while it is
extracted, so a package changed during install is refused. Install,
rollback, removal and recovery of one slot take a per-slot lock
(`.serveslot-lock`), so a CLI install and a daemon rollback do not
interleave. Temporary files are created with fresh random names
(`create_new`) and renamed into place, so a planted symlink is not
followed. The status socket gives each client one second in total and
handles at most eight per turn, so a slow client cannot hold the daemon.

A trusted key may be limited to some plugin names with an `allow` line
in its `.pub` file (docs/PACKAGE.md). The runtime's own package and
release checksums need a key with the exact entry `serveslotd`: a key
without an `allow` line, or with `*`, cannot replace the runtime. A
runtime version installed while serveslotd was stopped starts on trial,
like one installed while it ran, and goes back to the previous version
if it fails during the trial; the last version that passed is kept in
`good` beside `current`. On Windows each plugin's granted paths are
recorded beside its work folder (`sandbox-grants`); a path the manifest
drops, or gives less access, loses its entry at the next start, and
uninstalling removes every recorded entry.

### Slots folder

The slots folder (`/var/lib/serveslot/slots`, or `--root`) and the trust
folder must be writable only by root or the user serveslotd runs as:
whoever can write them can run code as a plugin or trust their own key,
without a signature check. The packages and the installer keep these
permissions; do not loosen them.

In a user session (`systemctl --user`, no root; docs/INSTALL.md) plugins
run as that user. Each starts in its own user namespace mapping only that
uid, which gives it the private `/dev`, the empty network namespace and a
process limit counted for the plugin alone; Landlock keeps it out of the
user's home (e.g. `~/.ssh`) and the other plugins' folders, and the control
socket answers no peer outside serveslotd's user namespace. The list above
holds in this mode except "runs as `nobody`".

`scripts/hostile_check.py` runs a hostile plugin against all of the above,
as root and (`--user`) in a user session; it runs in CI on x86_64 and
aarch64 (results/*-guvenlik*.json).

## Known limits

- Other processes' command lines (`/proc/<pid>/cmdline`) and the fd
  numbers of another plugin (`/proc/<pid>/fd`, not their targets) are
  visible: do not pass secrets as plugin arguments.
- Netlink sockets can be opened; with `net = "none"` they only see the
  plugin's own empty network namespace.
- Without the cgroup v2 `pids` controller the process limit is
  `RLIMIT_NPROC`, counted per user: one plugin's fork bomb can then stop
  other plugins running as `nobody` from starting processes (the host and
  serveslotd are not affected). Without cgroup v2 memory is limited with
  `RLIMIT_DATA` and the CPU share is not enforced.
- Kernels without Landlock or seccomp run plugins with a warning (or refuse
  `strict = true` plugins); Landlock ABI < 6 does not scope signals and
  abstract sockets: plugins running as the same user can then signal each
  other.
- In a user session without unprivileged user namespaces (disabled by
  the distribution, or restricted by AppArmor as on Ubuntu 23.10+ without
  a profile for serveslotd) plugins get no private `/dev` and no empty
  network namespace, and a fork bomb is only capped by the cgroup `pids`
  controller; serveslotd warns at start.
- A plugin's manifest is its author's: an administrator should read it
  (`serveslotd inspect <file.slot>`) before trusting the key that signed it.
- A record lent in place (`try_recv_with` on a lossless subscriber,
  `Subscriber::borrow` on any, C `ssp_recv_begin`, Python `Topic.borrow`)
  lives in memory the publisher can write: a hostile publisher can change it while it is
  read; `Borrowed::intact()` catches an honest overwrite, not a hostile one (in C, the return value
  of `ssp_recv_end`). Copy before validating when the publisher is not
  trusted. The stall guard gives up on a lossless reader after five kills
  and leaves it failed.
- A plugin that stays root (root runtime with `RunAs::Same`, the embedded
  default) keeps uid 0 and so owner access to root's files the sandbox
  lets it reach, but holds no capability: it cannot create device nodes,
  mount, load modules or bypass file permissions.
- Without `needs.net`, `/run`, `/tmp` and `/var/tmp` are empty for a plugin
  apart from its own folders and declared paths, so other programs' Unix
  sockets there (user and system bus, the user's systemd, resolved, X11)
  are out of reach. A socket elsewhere (in a declared folder, under
  `/var/lib` or a home folder) can still be connected to by path; without
  a mount namespace (user session without user namespaces) nothing is
  hidden. Plugins with `needs.net` see these directories as before.
- A declared path may not go through a symlink inside a folder the plugin
  can write: the plugin is refused at start (it could have planted it).
- A plugin cannot leave its process group (`setsid`, `setpgid` refused),
  so a stop reaches all of its processes; with cgroup v2 the runtime also
  kills the plugin's cgroup on exit.
- Before Landlock ABI 6 (Linux 6.12) a plugin can signal other processes
  of its own uid: in a user session the user's programs and other
  plugins, as the embedded host's default (`RunAs::Same`) the host's
  user. Signals to the runtime's pid and process group are refused, but
  `kill()` also accepts the id of any of its threads. Root serveslotd
  runs plugins as `nobody` (no signal to root's processes); use Linux
  6.12+ to scope signals for plugins sharing a uid.
- A plugin of the runtime's uid (user session, `RunAs::Same`) can make a
  topic ring it only reads writable again (chmod of the shared memory,
  reopen through `/proc`). It then acts as a second publisher of that
  topic: readers stay memory-safe (B5) but may get its records. Root
  serveslotd is not affected (plugins run as `nobody`, rings are root's).
- Kernel vulnerabilities are out of scope.

## macOS and Windows

Plugins run as the user who started the runtime, each in its own sandbox:
a Seatbelt profile (macOS) or an AppContainer with a Job object
(Windows). A plugin reads and writes only its own folder, its work dir,
what its manifest declares and read-only system directories; it has no
network unless `needs.net` says so; it cannot signal another plugin or
the runtime, open them (Windows: terminate, read memory, duplicate
handles), read the user's files, the runtime's state dir or another
plugin's files, or write into a login-autostart folder. Its processes are
capped at `limits.processes` (default 512): on Windows the Job object
refuses the next process; on macOS the runtime counts the plugin's
process group every tick and kills the plugin when it is over.
`crates/serveslot-core/tests/sandbox.rs` (`hostile_plugin_is_contained`,
`fork_bomb_stays_inside_its_plugin`) checks this in CI.

Known limits there:

- macOS: a plugin can read other processes' task information (memory
  size, CPU times; not their memory) and file metadata (`stat`) outside
  its paths; Seatbelt does not restrict these.
- macOS: the process cap is checked once per tick (50 ms in serveslotd),
  so a fast fork bomb can overshoot it until then; a child that leaves the
  plugin's process group (`setpgid`, `setsid`) is not counted. The
  user's own process limit (`kern.maxprocperuid`) still applies.
- macOS: memory is watched by the runtime, CPU is not limited.
- Windows: the process cap counts processes, not threads.
