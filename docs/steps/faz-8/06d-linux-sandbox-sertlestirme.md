# 06d — Linux sandbox sertleştirme (inceleme bulguları)

**Amaç:** 06b'nin sandbox ve süreç bulguları (X1–X5, X7–X9, K3, K1'in aynı-uid kalanı) kapanır.

**Önkoşul:** 06b.

**Oku:** crates/serveslot-core/src/platform/linux/{sandbox,child,limits}.rs, sandbox_tables.rs, scripts/hostile_check.py.

**Yapılacaklar**
- X1: `needs.net` yoksa yol ile Unix soketine bağlanma engellenir (Landlock Unix-soket hakkı varsa o; yoksa /run, /tmp, XDG_RUNTIME_DIR üstüne tmpfs ya da AF_UNIX socket'i yalnız socketpair için).
- X2: kök çalışma zamanı + RunAs::Same → yetenekler düşürülür (sınır kümesi, SECBIT_NOROOT) ya da nobody; mknod/fanotify_init seccomp'ta.
- X3/X4/K3: PID ad alanı ve/veya cgroup.kill; setsid kaçışı durdurulur; sinyal kapsamı strict için gerekli.
- X5: bildirilen yollar sembolik bağ izlemeden çözülür. X7: net=none'da yalnız AF_UNIX/AF_NETLINK. X8: armv7 socketcall doğrulanır. X9: pidfd_getfd, kcmp, process_madvise; close_range.
- hostile_check.py'ye yeni saldırılar (unix_bus, setsid_escape, kill_parent, af_smc).

**Bitti sayılır:** Yeni saldırılar hostile_check'te reddedilir (CI x86_64 + aarch64); kalan sınırlar SECURITY.md'de.

**Kapsam dışı:** macOS/Windows sandbox mekanizma değişikliği (yalnız belge).
