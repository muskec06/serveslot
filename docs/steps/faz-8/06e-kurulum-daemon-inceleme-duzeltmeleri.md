# 06e — Kurulum, imza ve daemon: inceleme bulguları

**Amaç:** 06b'nin kurulum/güncelleme/daemon bulguları (P3–P9, X6) kapanır.

**Önkoşul:** 06b.

**Oku:** crates/serveslot-core/src/{install,package,sign,selfupdate}.rs, crates/serveslotd/src/{lib,status,package}.rs, platform/windows/sandbox.rs.

**Yapılacaklar**
- P3: kurulumda `validate` + kurulu kümeyle `validate_set`; başlangıçta tek bozuk slot tüm daemon'u durdurmaz.
- P4: anahtar kapsamı (izinli ad kalıpları, çalışma zamanı rolü) ya da çalışma zamanı için ayrı güven klasörü — tasarım kararı DECISIONS'a.
- P5: çalışma zamanı sürümü değiştiyse başlangıçta deneme sayılır. P6: üye özeti yazmadan önce denetlenir. P7: slot değişikliklerinde flock. P8: geçici dosyalar create_new + rename. P9: durum istemcisine toplam süre sınırı.
- X6: Windows'ta SID başına verilen yollar kaydedilir, fark geri alınır.

**Bitti sayılır:** Her bulgu testli düzeltildi ya da SECURITY.md'de gerekçeli.

**Kapsam dışı:** Ücretli dış denetim.
