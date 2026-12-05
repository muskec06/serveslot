# 05b — C ve Python SDK'ları macOS'ta

**Amaç:** Tek dosyalık C ve Python SDK'ları macOS'ta çalışsın.

**Önkoşul:** 03a (proto/Rust SDK macOS), 05 (çekirdek macOS'ta derleniyor; sdks testi çalışma zamanını başlatır).

**Oku:** sdk/c/serveslot_plugin.h; sdk/python/serveslot_plugin.py; crates/serveslot-proto/src/platform/macos.rs.

**Yapılacaklar**
- Kontrol soketi akış: 4 baytlık uzunlukla çerçeve okuma, fd'ler ilk baytlarla (her iki SDK).
- futex yerine `__ulock_wait`/`__ulock_wake` (C: doğrudan; Python: ctypes ile libSystem).
- `MSG_NOSIGNAL` yerine `SO_NOSIGPIPE`; `MSG_CMSG_CLOEXEC` yerine alınan fd'lere FD_CLOEXEC.
- core tests/sdks.rs ve stage tests/polyglot.rs macOS'ta yeşil.

**Bitti sayılır:** sdks ve polyglot testleri macOS CI'da yeşil; Linux'ta check.sh yeşil.

**Kapsam dışı:** Yeni SDK özelliği (kayıpsız konu C/Python'da ayrı iş).
