# macOS'ta kırılan yerler (faz-2/01 çıktısı, adım 02–05'in girdisi)

Kaynak: GitHub Actions macos-15 koşusu (results/2026-12-05-arm64-macos-ortam.json) ve yerelde
`cargo check --target aarch64-apple-darwin -p <crate>` (bağlama gerekmez; serveslot-bench hariç: zstd-sys
C derlemesi macOS cc istiyor). Hata zincirlemeli: her crate serveslot-proto'ya bağlı; proto yamanınca sdk'da durur.
Aşağıdaki envanter bu yüzden derleme hatası + kaynak taramasıdır.

| Crate / modül | Linux'a özgü | macOS karşılığı | Adım |
| --- | --- | --- | --- |
| proto/wire.rs | `SocketFlags::CLOEXEC`, `MSG_NOSIGNAL`, `MSG_CMSG_CLOEXEC`; **SOCK_SEQPACKET** | socketpair sonrası `fcntl(FD_CLOEXEC)`, `SO_NOSIGPIPE`, alınan fd'lere FD_CLOEXEC; macOS AF_UNIX'te SEQPACKET yok → akış + uzunluk çerçevesi (protokol aynı kalır) | 02/03 |
| proto/layout.rs | memfd, futex sözcükleri (yerleşim) | yerleşim aynı; yalnız belge | 03 |
| sdk/ring.rs, map.rs | `memfd_create`, futex wait/wake | `shm_open`+`shm_unlink`+`ftruncate`; `os_sync_wait_on_address` (14.4+) / `__ulock_wait` | 03 |
| sdk/sys.rs | ioctl istek tipleri (u32/u64 genişlik) | platforma göre tip | 02 |
| sdk/devices.rs, core/devices.rs | `MSG_NOSIGNAL`, ioctl | `SO_NOSIGPIPE`; cihazlar macOS'ta kapsam dışı ya da sınırlı | 02/05 |
| core/bus.rs | memfd, `/proc/self/fd` | shm; fd listesi `proc_pidinfo` ya da tutulan liste | 03 |
| core/sandbox.rs, sandbox_tables.rs | Landlock, seccomp, ad alanları, mount, prctl | Seatbelt (SBPL profili manifestten) | 04 |
| core/supervisor.rs | `PR_SET_PDEATHSIG`, unshare/CLONE_NEW*, /dev gizleme, cgroup, `/proc` | kqueue `EVFILT_PROC` ile ebeveyn izleme; ad alanı yok; RLIMIT | 02/05 |
| core/limits.rs | cgroup v1/v2, `/proc` | RLIMIT yedeği (bugün cgroup v1 yolu) | 05 |
| serveslotd/systemd.rs | sd_notify, journald | launchd + os_log / dosya | 06 |
| C/Python SDK | futex, `MSG_NOSIGNAL`, CLOEXEC | adım 03'teki eşdeğerler | 03 |

Sonuç: macOS işinin en büyük kalemleri SEQPACKET yokluğu (kontrol kanalı çerçevesi), bellek/uyandırma ve
sanal alan. Linux davranışı değişmeden kalmalı; ölçümler adım 02'de yeniden alınır.
