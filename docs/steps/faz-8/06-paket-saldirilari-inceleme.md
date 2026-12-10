# 06 — Paket/güncelleme saldırıları ve kod incelemesi

**Amaç:** Kötü paket kurulumu ve güncelleme yolu saldırıları reddedilir; çekirdek bağımsız bir gözle incelenir.

**Önkoşul:** 01.

**Oku:** crates/serveslot-core/src/package.rs, install.rs, sign.rs, selfupdate.rs; THREAT_MODEL.md.

**Yapılacaklar**
- Testler: sürüm düşürme, eski imzalı paketi tekrar kurma, yol geçişi (`../`, mutlak yol), sembolik/sabit bağ, sıkıştırma bombası, aşırı büyük manifest, imzasız/yanlış anahtar, denetim soketine yetkisiz bağlantı.
- Ayrı bir alt-ajanla (kod verilerek, sonuç verilmeden) güvenlik incelemesi; bulgular doğrulanır, düzeltilir veya gerekçeyle kapatılır.

**Bitti sayılır:** Her saldırının testi yeşil; inceleme bulguları kapandı, özet results/'ta.

**Kapsam dışı:** Ücretli dış denetim (kullanıcı kararı).
