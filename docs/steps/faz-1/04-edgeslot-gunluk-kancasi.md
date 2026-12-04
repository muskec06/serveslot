# 04 — Edgeslot: eklenti günlüğü kancası

**Amaç:** journald aktarımını dosya izlemeden (D-011) çekirdek kancasına taşımak.

**Oku:** hostslotd/src/systemd.rs; Edgeslot supervisor.rs (`RotatingLog`, log iş parçacığı).

**Yapılacaklar**
- Edgeslot: Config'te isteğe bağlı satır alıcısı (eklenti adı + satır); dosya günlüğü varsayılan kalır.
- hostslotd: LogFollower kaldırılır, kanca journald'a yazar; çalışırken eklenen eklentinin ilk satırları da gider.

**Bitti sayılır:** systemd_check.py yeşil; LogFollower yok.

**Kapsam dışı:** Uzak günlük toplama.
