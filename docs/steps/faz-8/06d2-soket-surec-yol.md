# 06d2 — Unix soketleri, süreç kaçışı, yollar (X1, X3/X4/K3, X5, K1 aynı uid, X9 fd yarışı)

**Amaç:** 06d'nin ikinci yarısı: kalan Linux sandbox bulguları kapanır.

**Önkoşul:** 06d1.

**Oku:** crates/serveslot-core/src/platform/linux/{sandbox,child,limits}.rs, supervisor.rs (durdurma), scripts/hostile_check.py.

**Yapılacaklar**
- X1: `needs.net` yoksa yol ile Unix soketine bağlanma engellenir (Landlock Unix-soket hakkı varsa o; yoksa /run, /tmp, XDG_RUNTIME_DIR üstüne tmpfs ya da AF_UNIX socket'i yalnız socketpair için).
- X3/X4/K3: PID ad alanı ve/veya cgroup.kill; setsid kaçışı durdurulur; Landlock ABI < 6'da sinyal kapsamı.
- X5: bildirilen yollar sembolik bağ izlemeden çözülür.
- K1 aynı uid: salt okunur memfd'nin chmod ile geri açılması (seal veya ayrı uid).
- X9: gömülü hostta miras fd CLOEXEC yarışı (close_range).
- hostile_check'e yeni saldırılar (unix_bus, setsid_escape, kill_parent).

**Bitti sayılır:** Yeni saldırılar hostile_check'te reddedilir (CI x86_64 + aarch64); kalan sınırlar SECURITY.md'de.

**Kapsam dışı:** macOS/Windows sandbox mekanizma değişikliği (yalnız belge).
