# 02 — Bağımlılık, lisans ve güvenlik denetimi

**Amaç:** Çift lisans (D-047) ürün ikililerine giren her bağımlılığın lisansıyla uyumlu; bilinen güvenlik açığı yok.

**Önkoşul:** 01.

**Oku:** Cargo.lock (sayım komutlarıyla), crates/serveslot-bench/Cargo.toml (kıyas crate'i ürüne girmez).

**Yapılacaklar**
- Ürün ikilileri (serveslotd, serveslot, SDK'lar, C/Python SDK) için bağımlılık listesi ve lisansları (`cargo metadata` ile, ek araç gerekmeden); izin verilenler listesi (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode) dışında kalan raporlanır.
- RustSec danışma veritabanına karşı denetim (CI'da `cargo audit` ya da eşdeğeri; araç kurulumu yalnız CI'da).
- THIRD_PARTY_NOTICES dosyası paketlere girer.

**Bitti sayılır:** results/<tarih>-lisans-denetimi.json; uyumsuz lisans 0, açık 0 (ya da gerekçeli istisna DECISIONS'ta).

**Kapsam dışı:** Kıyas crate'inin bağımlılıkları (yayınlanmaz).
