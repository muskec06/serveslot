# 04 — macOS paketi

**Amaç:** Apple Silicon için tar.gz ve .pkg: serveslotd + launchd plist + SDK'lar.

**Önkoşul:** 03.

**Oku:** docs/SERVER.md "macOS (launchd)", scripts/launchd_check.py.

**Yapılacaklar**
- `scripts/package_macos.sh`: tar.gz ve `pkgbuild` ile .pkg (imzasız); CI'da kur → launchd altında örnek eklenti → kaldır.
- Gatekeeper: imzasız ikilinin davranışı belgelenir (quarantine bayrağı).

**Bitti sayılır:** macos-15 CI'da kur/çalıştır/kaldır yeşil; results/<tarih>-macos-paket.json.

**Kapsam dışı:** Apple Developer ID imzası ve noterlik (ücretli hesap: kullanıcı kararı).
