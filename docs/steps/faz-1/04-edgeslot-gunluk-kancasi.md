# 04 — Çekirdek: eklenti günlüğü kancası

**Amaç:** journald aktarımını dosya izlemeden (D-011) çekirdek kancasına taşımak.

**Oku:** crates/serveslotd/src/systemd.rs; crates/serveslot-core/src/supervisor.rs (`RotatingLog`, log iş parçacığı).

**Yapılacaklar**
- serveslot-core: Config'te isteğe bağlı satır alıcısı (eklenti adı + satır); dosya günlüğü varsayılan kalır.
- serveslotd: LogFollower kaldırılır, kanca journald'a yazar; çalışırken eklenen eklentinin ilk satırları da gider.

**Bitti sayılır:** systemd_check.py yeşil; LogFollower yok.

**Kapsam dışı:** Uzak günlük toplama.
