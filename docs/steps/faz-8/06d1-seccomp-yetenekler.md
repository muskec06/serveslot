# 06d1 — seccomp ve yetenekler (inceleme bulguları X2, X7, X8, X9)

**Amaç:** 06b'nin seccomp ve yetenek bulguları kapanır; 06d'nin ilk yarısı (06d → 06d1/06d2).

**Önkoşul:** 06c.

**Oku:** crates/serveslot-core/src/platform/linux/{sandbox,child}.rs, sandbox_tables.rs, scripts/hostile_check.py.

**Yapılacaklar**
- X2: kök çalışma zamanında kök kalan eklenti tüm yetenekleri bırakır (sınır kümesi, SECBIT_NOROOT kilitli, capset boş); seccomp aygıt mknod'u (S_IFCHR/S_IFBLK) ve fanotify_init'i reddeder, FIFO açık kalır.
- X7: `needs.net` yoksa yalnız AF_UNIX ve AF_NETLINK soketleri (izin listesi).
- X8: arm'da socketcall(SYS_SOCKET) de reddedilir (EABI'de zaten ENOSYS).
- X9: pidfd_getfd ve process_madvise reddedilir; kcmp açık kalır (Mesa aynı dosya karşılaştırması için kullanır, ptrace erişimi gerektirir).
- Testee `sys-probe`/`hostile` yeni denemeler; hostile_check DENIED'e eklenir.

**Bitti sayılır:** sandbox.rs ve hostile_check (kök kip) yeni denemeleri reddeder; CI x86_64 + aarch64 (root ve --user) yeşil.

**Kapsam dışı:** X1, X3/X4/K3, X5, K1 aynı-uid, inherited-fd CLOEXEC yarışı (06d2).
