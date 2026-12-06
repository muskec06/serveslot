# 06a — Windows: servis ve günlük

**Amaç:** serveslotd Windows servisi (SCM) olarak; eklenti satırları Olay Günlüğü'ne; çökmede SCM yeniden başlatır.

**Önkoşul:** 05b.

**Oku:** crates/serveslotd/src/launchd.rs, systemd.rs; scripts/launchd_check.py (denetim listesi).

**Yapılacaklar**
- Servis giriş noktası (`StartServiceCtrlDispatcherW`), durdurma, hata eylemleri (`sc failure`).
- Günlük kancası: ReportEvent, eklenti adıyla.
- scripts/windows_service_check.py (launchd_check'in servis/günlük denetimleri) + CI adımı.

**Bitti sayılır:** servis denetimleri Windows CI'da yeşil; docs/SERVER.md Windows bölümü.

**Kapsam dışı:** Paket, kendini güncelleme (06b), kıyas.
