# 06 — Windows: servis, günlük, paket ve kendini güncelleme

**Amaç:** serveslotd Windows servisi (SCM) olarak; eklenti satırları Olay Günlüğü'ne; imzalı paket ve geri alma; çalışma zamanı güncellemesi.

**Önkoşul:** 05.

**Oku:** crates/serveslotd/src/launchd.rs, systemd.rs; scripts/launchd_check.py (denetim listesi).

**Yapılacaklar**
- Servis giriş noktası (`StartServiceCtrlDispatcherW`), durdurma/yeniden başlatma (hata eylemleri).
- Günlük kancası: ReportEvent (ya da ETW), eklenti adıyla.
- Kendini güncelleme: Windows'ta çalışan exe kilitli → execve yerine yeni süreç + devir; yuva düzeni aynı.
- scripts/windows_service_check.py (launchd_check denetimlerinin karşılığı).
- Büyükse 06a (servis+günlük) / 06b (paket+güncelleme) diye böl.

**Bitti sayılır:** servis denetimleri Windows CI'da yeşil; docs/SERVER.md Windows bölümü.

**Kapsam dışı:** Kıyas.
