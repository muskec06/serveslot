# 03 — Gözlemlenebilirlik: durum ve metrikler

**Amaç:** İşletmeci serveslotd'nin içini görür: eklenti başına durum, yeniden başlatma sayısı, çalışma süresi, konu başına kayıt/düşen kayıt sayısı.

**Önkoşul:** 01.

**Oku:** crates/serveslotd/src/run.rs, crates/serveslot-core/src/supervisor.rs, docs/SERVER.md.

**Yapılacaklar**
- `serveslotd status [--json]`: çalışan servise yerel denetim soketi üzerinden sorar (yalnız root/aynı kullanıcı; ağ dinleyicisi yok).
- İsteğe bağlı Prometheus metin biçimi dosyası (`--metrics-file`), düğüm dışa aktarıcısının textfile toplayıcısı için; ağ portu açılmaz.
- Testler ve docs/SERVER.md bölümü.

**Bitti sayılır:** status/metrikler testte doğru sayıları verir; ek yük ölçüldü (boşta CPU).

**Kapsam dışı:** HTTP uç noktası, uzak izleme hizmetleri.
