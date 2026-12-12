# 06d3 — Süreç kaçışı ve aynı uid memfd (K3, X3, X4, K1 kalanı)

**Amaç:** 06d'nin son parçası: kalan süreç ve paylaşımlı bellek bulguları.

**Önkoşul:** 06d2.

**Oku:** crates/serveslot-core/src/platform/linux/{child,limits}.rs, supervisor.rs (durdurma, `Group`), crates/serveslot-proto/src/platform/linux.rs (`shared_memory_ro`).

**Yapılacaklar**
- K3/X4: setsid ile süreç grubundan kaçan torun durdurmada ve sınırlarda yakalanır (cgroup.kill; cgroup yoksa alt-biçici olarak soy ağacı taraması).
- X3: Landlock ABI < 6'da eklentinin çalışma zamanına ve aynı uid'li eklentilere sinyali (PID ad alanı veya seccomp kill hedef denetimi mümkün değilse belgelenmiş sınır).
- K1: aynı uid'li eklentinin salt okunur memfd'yi chmod ile geri açması (F_SEAL_WRITE/F_SEAL_FUTURE_WRITE veya ayrı uid; ölç).
- hostile_check / sandbox.rs: `setsid_escape`, `kill_parent`.

**Bitti sayılır:** Yeni saldırılar reddedilir veya belgeli sınırdır; CI yeşil.

**Kapsam dışı:** macOS/Windows mekanizma değişikliği (yalnız belge).
