# 04a — Sunucu kipi: systemd entegrasyonu

**Amaç:** Linux sunucuda üretime benzer işletim: servis yöneticisiyle uyum ve ölçek.

**Oku:** Edgeslot packaging/edgeslotd.service, crates/edgeslotd/src/limits.rs (cgroup), selfupdate.rs.

**Yapılacaklar**
- systemd entegrasyonu: `Type=notify` (sd_notify, std ile soket üzerinden), cgroup alt ağacı devri
  (`Delegate=yes`) ile eklenti başına cgroup, günlüklerin journald'a gitmesi (eklenti adıyla).
- Unit dosyası ve kısa işletim belgesi (İngilizce, docs/SERVER.md).

**Bitti sayılır:** systemd'li ortamda (VM ya da kapsayıcı) servis olarak çalışıyor; uçtan uca kontrol betiği ve sonucu repoda.

**Kapsam dışı:** 100 eklenti yük testi ve uzun koşu (04b); filo yönetimi, uzaktan güncelleme.
