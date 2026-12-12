# 06f — Anahtar kapsamı, çalışma zamanı denemesi, Windows ACL (P4, P5, X6)

**Amaç:** 06b'nin kalan kurulum/güncelleme bulguları kapanır.

**Önkoşul:** 06e.

**Oku:** crates/serveslot-core/src/{sign,selfupdate,install}.rs, crates/serveslotd/src/lib.rs, platform/windows/sandbox.rs.

**Yapılacaklar**
- P4: güvenilen anahtar kapsamı (izinli ad kalıpları, çalışma zamanı rolü) ya da çalışma zamanı için ayrı güven klasörü — tasarım kararı DECISIONS'a, testli.
- P5: daemon kapalıyken uygulanan çalışma zamanı güncellemesi başlangıçta deneme sayılır.
- X6: Windows'ta SID başına verilen yollar kaydedilir; manifest değişince veya kaldırmada fark geri alınır.

**Bitti sayılır:** Her bulgu testli düzeltildi ya da SECURITY.md'de gerekçeli.

**Kapsam dışı:** Ücretli dış denetim, yayın anahtarı.
