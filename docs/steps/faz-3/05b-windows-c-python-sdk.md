# 05b — Windows: C ve Python SDK

**Amaç:** C başlığı ve Python modülü Windows'ta (handle'lı kontrol kanalı, bölüm eşleme, olayla uyandırma).

**Önkoşul:** 03.

**Oku:** sdk/c/serveslot_plugin.h (platform bloğu); sdk/python/serveslot_plugin.py.

**Yapılacaklar**
- C: `_WIN32` platform bloğu (MSVC ile derlenir); Python: ctypes ile kernel32.
- sdks ve polyglot testleri Windows'ta.

**Bitti sayılır:** sdks 2/2, polyglot 1/1 Windows CI'da yeşil.

**Kapsam dışı:** Kıyas.
