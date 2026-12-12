# 06d2 — Unix soketleri, yollar, fd yarışı (X1, X5, X9 kalanı)

**Amaç:** 06d'nin ikinci parçası (06d2 → 06d2/06d3).

**Önkoşul:** 06d1.

**Oku:** crates/serveslot-core/src/platform/linux/child.rs, supervisor.rs (`sandbox_rules`), scripts/hostile_check.py.

**Yapılacaklar**
- X1: `needs.net` yoksa ve bağlama ad alanı varsa /run, /tmp, /var/tmp boş tmpfs; eklentinin klasörü, exec'i, çalışma klasörü ve bildirilen yollar geri bağlanır (Landlock'un yol ile Unix soketi bağlantısını sınırlamadığı çekirdekler için).
- X5: bildirilen yol, eklentinin yazabildiği bir klasördeki sembolik bağdan geçiyorsa eklenti başlatılmaz.
- X9: çocukta close_range(3.., CLOEXEC); gömülü hostun açılış taramasından sonra açılan fd'ler sızmaz.
- hostile_check: `unix_bus` (kök kip: /run'da herkese açık soket; kullanıcı kipi: /run/user/<uid>/systemd/private).

**Bitti sayılır:** sandbox.rs `unix_sockets_by_path_need_net`, hostile_check kök ve kullanıcı kipinde yeşil (CI x86_64 + aarch64).

**Kapsam dışı:** setsid kaçışı/PID ad alanı (K3/X3/X4) ve aynı uid memfd (K1) → 06d3.
