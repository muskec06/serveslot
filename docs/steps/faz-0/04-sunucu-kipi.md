# 04 — Sunucu kipi: systemd altında çok eklenti

**Amaç:** Linux sunucuda üretime benzer işletim: servis yöneticisiyle uyum ve ölçek.

**Oku:** Edgeslot packaging/edgeslotd.service, crates/edgeslotd/src/limits.rs (cgroup), selfupdate.rs.

**Yapılacaklar**
- systemd entegrasyonu: `Type=notify` (sd_notify, std ile soket üzerinden), cgroup alt ağacı devri
  (`Delegate=yes`) ile eklenti başına cgroup, günlüklerin journald'a gitmesi (eklenti adıyla).
- Yük testi: 100 eklenti; açılış süresi, toplam bellek, eklenti başına ek yük, eklenti çökmelerinde
  yeniden başlatma; uzun koşu (≥1 saat) RSS/fd eğilimi.
- Unit dosyası ve kısa işletim belgesi (İngilizce, docs/SERVER.md).

**Bitti sayılır:** systemd'li ortamda (VM ya da kapsayıcı) servis olarak çalışıyor; 100 eklenti ölçümü repoda.

**Kapsam dışı:** Filo yönetimi, uzaktan güncelleme.
