# 03 — Windows: halkada bekle/uyandır

**Amaç:** Süreçler arası bekle/uyandır (Linux futex, macOS ulock karşılığı) ve kayıpsız konu Windows'ta.

**Önkoşul:** 02a, 02b, 02c.

**Oku:** crates/serveslot-proto/src/platform/macos.rs (`wait`, `wake_all`); crates/serveslot-sdk/src/ring.rs.

**Yapılacaklar**
- Olay nesnesi (konu başına, handle olarak geçirilir) ya da kısa dönüş + olay; WaitOnAddress yalnız süreç içi olduğundan kullanılmaz (doğrula, belgele).
- bus/devices testleri, kayıpsız konu testi, 4 MiB kayıt testi Windows'ta.

**Bitti sayılır:** çekirdek bus testleri ve serveslot-stage large Windows CI'da yeşil.

**Kapsam dışı:** Kıyas (07).
