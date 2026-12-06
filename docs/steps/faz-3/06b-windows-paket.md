# 06b — Windows: imzalı paket ve geri alma

**Amaç:** Windows'ta imzalı paket kurulumu ve kötü sürümün geri alınması (slot `current`/`previous` işaretçileri).

**Önkoşul:** 06a.

**Oku:** crates/serveslot-core/src/install.rs; crates/serveslotd/tests/package.rs; scripts/launchd_check.py (paket bölümü).

**Yapılacaklar**
- `current`/`previous` symlink'i Windows'ta yetki ister → sürüm adını tutan dosya (yeniden adlandırmayla atomik).
- package testi Windows'ta; windows_service_check.py'ye paket denetimleri.

**Bitti sayılır:** package testi ve paket denetimleri Windows CI'da yeşil.

**Kapsam dışı:** Çalışma zamanının kendini güncellemesi, ACL temizliği (06c), kıyas.
