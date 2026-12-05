# 06a — launchd altında serveslotd

**Amaç:** systemd entegrasyonunun macOS karşılığı (06'nın ilk yarısı; paket/kendini güncelleme 06b).

**Önkoşul:** 05.

**Oku:** crates/serveslotd/src/{lib.rs, systemd.rs}; packaging/serveslotd.service.

**Yapılacaklar**
- packaging/ altında launchd plist (KeepAlive, günlük yolu).
- Günlük kancası (`Config.line_sink`, D-024) unified logging'e (syslog(3) üzerinden) yazar.
- Çalışma zamanı SIGKILL ile ölünce eklentiler yetim kalmamalı (macOS'ta PDEATHSIG yok; 05'ten devir): yeniden başlayan serveslotd eski grupları bulup durdurur; testi vardır.

**Bitti sayılır:** scripts/launchd_check.py (systemd_check'in karşılığı) macOS CI'da yeşil; results/.

**Kapsam dışı:** Paket kurma/geri alma ve kendini güncelleme launchd altında (06b); paket deposu, notarization.
