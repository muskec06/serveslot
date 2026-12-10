# 06 — Paket/güncelleme saldırıları ve kod incelemesi

**Amaç:** Kötü paket kurulumu ve güncelleme yolu saldırıları reddedilir; çekirdek bağımsız bir gözle incelenir.

**Önkoşul:** 01.

**Oku:** crates/serveslot-core/src/package.rs, install.rs, sign.rs, selfupdate.rs; THREAT_MODEL.md.

**Yapılacaklar**
- Testler: sürüm düşürme, eski imzalı paketi tekrar kurma, yol geçişi (`../`, mutlak yol), sembolik/sabit bağ, sıkıştırma bombası, aşırı büyük manifest, imzasız/yanlış anahtar, denetim soketine yetkisiz bağlantı (istek başına eş kimliği; Windows adlandırılmış boru ACL'i). Sürüm düşürme koruması şu an yok (THREAT_MODEL B7/B8). slots klasörünün yazma izni gereksinimi SECURITY.md'ye (B10).
- Ayrı bir alt-ajanla (kod verilerek, sonuç verilmeden) güvenlik incelemesi; bulgular doğrulanır, düzeltilir veya gerekçeyle kapatılır.

**Bitti sayılır:** Her saldırının testi yeşil; inceleme bulguları kapandı, özet results/'ta.

**Kapsam dışı:** Ücretli dış denetim (kullanıcı kararı).
