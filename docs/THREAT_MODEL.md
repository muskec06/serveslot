# Serveslot threat model

What Serveslot protects, from whom, and which test shows it. Each trust
boundary below names the tests that cover it today, or the phase 8 step
(`docs/steps/faz-8/`) that adds the missing one. `SECURITY.md` lists what
is defended and its known limits; this file is the map behind it.

## Assets

| Asset | Why it matters |
| --- | --- |
| The host process (serveslotd, or the application embedding `libserveslot`) | Supervises every plugin; its crash or hang stops them all, and in embedded mode it is the user's application |
| Other plugins (their memory, files, rings, control channel) | A plugin must not read, corrupt or stall another |
| The user's and the system's files, network and devices | Reachable only as far as a manifest declares (`needs.*`) |
| Installed packages and the slots folder | What runs next; a swapped package is code execution |
| Signing keys and trusted key list | Whoever signs with a trusted key ships code |
| The status / control sockets | Install, remove and observe plugins |

## Attackers

| Attacker | Can | Cannot (assumed) |
| --- | --- | --- |
| **Hostile plugin** | Run any code inside its sandbox; write anything to the memory it was granted (its rings as publisher, the signal pages of topics it reads); send any bytes on its control channel; exit, hang, fork, allocate | Escape the kernel or the OS sandbox (out of scope) |
| **Hostile package** | Any bytes in a `.slot` file handed to install (paths, sizes, manifests, signatures) | Sign with a trusted key it does not hold |
| **Local user** (not the service user) | Use their own processes and files; connect to sockets they can reach | Read root-only or other-user files |
| **Hostile embedded application** | Everything: it is the host | — (it is trusted by definition; listed so no one relies on the opposite) |

Out of scope: kernel and hypervisor bugs, physical access, a compromised
trusted signing key, denial of service by the machine's owner.

## Trust boundaries

| # | Boundary | Attacker | Defence | Covered by | Missing → step |
| --- | --- | --- | --- | --- | --- |
| B1 | Plugin ↔ OS (files, network, syscalls, devices) | hostile plugin | Linux: nobody/user ns, no_new_privs, Landlock, seccomp (device mknod, fanotify, pidfd_getfd, process_madvise refused; without `needs.net` only Unix and netlink sockets), empty net ns, private /dev, `/run` `/tmp` `/var/tmp` hidden without `needs.net` (other programs' Unix sockets; faz-8/06d2), no declared path through a symlink in a writable folder, no `setsid`/`setpgid` and no signal or pidfd for the runtime (cgroup.kill on exit; faz-8/06d3), a root plugin of a root runtime loses every capability (bounding set, SECBIT_NOROOT; faz-8/06d1); macOS Seatbelt; Windows AppContainer, whose granted paths are recorded and revoked when the manifest drops them or the plugin is removed (faz-8/06f X6) | `scripts/hostile_check.py` (root and `--user`, x86_64 + aarch64); `crates/serveslot-core/tests/sandbox.rs` (all three platforms; `hostile_plugin_is_contained`, `fork_bomb_stays_inside_its_plugin` on macOS and Windows; Windows `dropped_grants_are_found`, `the_ledger_follows_the_rules`) | macOS: other processes' task info readable (SECURITY.md) |
| B2 | Plugin ↔ other plugins and host (signals, ptrace, /proc, abstract sockets, files) | hostile plugin | Separate uids or user ns, Landlock scoping (ABI 6+), Job objects (with a process cap), Seatbelt (`signal`/`process-info` same-sandbox only, process count watched by the runtime) | `hostile_check.py` (`kill_*`, `ptrace`, `vm_read`, `proc_*`, `victim_file`, `shm_victim`); `sandbox.rs` `hostile_plugin_is_contained` (`signal_*`, `inspect_*`, `victim_*`, `host_socket`) | macOS: a child leaving its process group escapes the process count |
| B3 | Plugin ↔ resources (memory, CPU, processes) | hostile plugin | cgroup v2 / RLIMIT, Job object limits; restart alone | `tests/limits.rs`; `hostile_check.py` `forkbomb`; smoke `chain_runs_and_only_killed_plugin_restarts` | — |
| B4 | Control channel (plugin → runtime messages) | hostile plugin | Length-checked frames, protocol version check, grants only declared topics and peers | `control.rs` unit tests (`grants_declared_topics_only`, `connects_only_to_declared_peers`, `version_mismatch_is_refused`); fuzz target `message` | — |
| B5 | Shared memory: ring written by its publisher, read by others | hostile publisher plugin | Readers clamp record length to `record_size`, check the sequence stamp before and after copying; subscribers get a read-only ring mapping | `bus.rs` `readonly_fd_cannot_be_mapped_writable`; Rust SDK `ring.rs` `garbage_ring_never_panics_a_subscriber`, `oversized_record_is_rejected` | The same against the C and Python SDKs and the embedded host's reader; ring fuzz target `fuzz::ring` (03c: 30 min, 9.7 M runs, no finding) |
| B6 | Shared memory: signal page (notify, waiters, joins, release) writable by every reader; each lossless reader's cursor page | hostile subscriber plugin | Each cursor sits in its own page, writable only by its reader; the publisher maps every page read-only (layout 2, protocol 5, D-088). Signal words are hints: subscribers sleep in adaptive slices, the publisher in 100 ms slices; a waiter woken early with nothing to do eight times in a row sleeps 5 ms, and a publisher never writes past the lowest cursor or the next record, plus capacity, so a forged `joins` word cannot hide a new reader (faz-8/06c). After five stall kills a reader stays failed. The runtime restarts a lossless reader whose cursor holds back a full ring for `lossless_stall` (10 s) and releases a dead reader's cursor; a lossless publisher can wait with a timeout | `ring.rs` `a_subscriber_maps_only_its_own_cursor`, `zeroed_waiter_count_does_not_stall_a_subscriber`, `released_cursor_unblocks_the_publisher`; `sdks.rs` `hostile_plugin_on_shared_memory` (10 attacks incl. `joins-frozen`, C/Python/Rust victims: 9 lossless and loss-free on Linux, macOS and Windows); `sdks.rs` `stall_guard_gives_up_on_a_reader_that_always_stalls`; `embedded.rs` `c_abi_lossless_publish_times_out`; `control.rs` `lossless_topic_grants_one_cursor_per_plugin` | A reader that holds its own cursor back delays the topic until the guard restarts it (10 s per round, failed after 5); on Windows the Python SDK's waiter count is a plain add (Linux/macOS: atomic), so it can delay another reader's wake-up by one 2 ms slice |
| B7 | Package install (`.slot` → slots folder) | hostile package | SHA-256 of every member, Ed25519 signature by a trusted key, regular-file members only, path, size and count limits (slot.toml ≤64 KiB, SHA256SUMS ≤1 MiB), all checked before anything is written; a trusted key counts only for the names its `allow` line covers, the runtime only with an exact `serveslotd` entry (P4, D-099); each member hashed against the signed sums before it is written (P6); new manifest validated alone and against installed slots (P3); temporary files `create_new` + rename (P8); packages are uncompressed tar (no decompression bomb) | `package.rs` (`rejects_unsafe_paths`, `tampered_package_is_rejected`, `signature_is_required_and_checked`); `tests/package_attacks.rs` (`packages_the_daemon_would_refuse_are_not_installed`, `members_are_checked_before_they_are_written`, traversal, absolute and backslash paths, symlink/hard link/dir/fifo members, size claims, too many members, huge manifest, unknown and duplicate members, unsigned/wrong key/tampered); `sign.rs` (`trusted_keys_are_scoped`); fuzz targets `package`, `signature`, `manifest` | — |
| B8 | Update and rollback (new version on probation, runtime self-update) | hostile package, local user | Probation with automatic rollback; signed release checksums; a version older than `current` is refused (runtime included) unless `--allow-downgrade` (D-092); per-slot lock for install, rollback, removal and recovery (P7); a runtime installed while serveslotd was down starts on trial (P5); a slot that fails at start is skipped, others run (P3) | serveslotd `signed_install_and_rollback`, `runtime_updates_in_place_and_rolls_back_a_crashing_version`, `release_sums.rs`; `package_attacks.rs` `older_versions_are_refused_unless_allowed`; `install.rs` `versions_order`, `slot_changes_wait_for_the_lock`; `selfupdate.rs` `a_version_installed_while_down_is_on_trial`; smoke `a_broken_slot_does_not_stop_the_others` | Automatic rollback still returns to `previous` (by design); no high-water mark: after an uninstall any signed version installs |
| B9 | Status / control sockets of serveslotd | local user | Socket mode 0600 / state dir permissions; user mode refuses peers outside its user namespace; 1 s total per client, at most 8 clients per turn (P9) | `hostile_check.py` `status_socket`, `state_dir`; `status.rs` `second_daemon_does_not_steal_the_socket`, `a_slow_client_is_cut_off` | Read-only and one request per connection, peer checked per connection (user mode); Windows has no status endpoint (no named pipe to protect) |
| B10 | Slots folder written by other means | local user with write access | Folder permissions only (installed by root or the service user) | — (SECURITY.md "Slots folder") | Anyone who can write the slots folder can run code as a plugin |
| B11 | Runtime code itself (`unsafe` at fd/mmap/FFI boundaries) | any input above | `unsafe` only at boundaries with a SAFETY comment | Code review; `clippy -D warnings` | Audit of every `unsafe`, ASan/TSan/Miri → 04 |
| B12 | Third-party crates | supply chain | Few dependencies, license audit, `Cargo.lock` with `--locked` | `scripts/license_audit.py` (CI); `scripts/rustsec_audit.py` (audit.yml: every push and weekly, fails on any vulnerability or yanked crate) | — |

## Platform differences

- **Linux** is the reviewed platform (root and user session). Defences B1–B3
  are tested by the hostile suite on x86_64 and aarch64.
- **macOS**: Seatbelt profile per plugin, process groups, kqueue exit
  watching. Sandbox tests and the hostile plugin test
  (`hostile_plugin_is_contained`, faz-8/05b) run in CI.
- **Windows**: AppContainer, Job objects, named pipes, events for wake-ups.
  Sandbox tests and the hostile plugin test run in CI.
- **Embedded mode**: the application is the host and is trusted. Plugins
  meet the same boundaries B1–B7. A hostile plugin must not crash or hang
  the application (B5, B6 matter most here).

## Out of scope

- Kernel, hypervisor and CPU side channels.
- A trusted signing key in the wrong hands: revoke it from the trusted key
  list.
- Secrets passed as plugin arguments (visible in `/proc/<pid>/cmdline`;
  SECURITY.md).
- Denial of service by an administrator or by the embedding application.
