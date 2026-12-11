# 06a — Paket ve güncelleme saldırıları

**Amaç:** Kötü paket kurulumu ve güncelleme yolu saldırıları reddedilir; sürüm düşürme koruması.

**Önkoşul:** 01.

**Oku:** crates/serveslot-core/src/package.rs, install.rs, sign.rs, selfupdate.rs; THREAT_MODEL.md B7–B10.

**Yapılacaklar**
- Testler: sürüm düşürme, eski imzalı paketi tekrar kurma, yol geçişi (`../`, mutlak yol, ters bölü), sembolik/sabit bağ ve diğer üye türleri, boyut iddiası (bomba), çok üye, aşırı büyük manifest, bilinmeyen/yinelenen üye, imzasız/yanlış anahtar/kurcalanmış.
- Sürüm düşürme koruması (`install::version_cmp`, `Policy`, `--allow-downgrade`).
- Denetim soketi (B9) ve slots klasörü izni (B10) SECURITY.md/THREAT_MODEL'e.

**Bitti sayılır:** Her saldırının testi yeşil; sonuç results/'ta.

**Kapsam dışı:** Bağımsız kod incelemesi (06b); ücretli dış denetim.
