# 06 — launchd altında serveslotd

**Amaç:** systemd entegrasyonunun macOS karşılığı.

**Önkoşul:** 05.

**Oku:** crates/serveslotd/src/{lib.rs, systemd.rs}; packaging/serveslotd.service.

**Yapılacaklar**
- packaging/ altında launchd plist (KeepAlive, günlük yolu).
- Günlük kancası (`Config.line_sink`, D-024) unified logging'e (`os_log`) ya da dosyaya yazar.
- Paket kurma/geri alma ve kendini güncelleme (D-025) launchd altında denenir.
- Çalışma zamanı SIGKILL ile ölünce eklentiler yetim kalmamalı (macOS'ta PDEATHSIG yok; 05'ten devir): yeniden başlayan serveslotd eski grupları bulup durdurur ya da eklenti tarafında kqueue EVFILT_PROC ile izlenir; testi vardır.

**Bitti sayılır:** launchd denetim betiği (systemd_check'in karşılığı) yeşil; results/.

**Kapsam dışı:** Paket deposu, notarization.
