# 03b — Paylaşımlı bellek saldırı bulgularının düzeltilmesi

**Amaç:** 03a'daki takılmaları kapatmak veya bilinen sınır olarak belgelemek (D-085).

**Önkoşul:** 03a.

**Oku:** results/2026-12-10-x86-paylasimli-bellek-saldirilari.json, crates/serveslot-sdk/src/ring.rs, sdk/c ve sdk/python halka okuyucuları, crates/serveslot-core/src/bus.rs.

**Yapılacaklar**
- Rust SDK: abonenin bekleme dilimi sınırlı (ör. ≤100 ms) olsun; `waiters` sıfırlansa da okuyucu ilerler (lossy zero-waiters bulgusu).
- Lossless: takılan/sahte imleçli okuyucuya karşı yayıncı tarafı: varsayılan sonlu bekleme + ilerlemeyen imleci çalışma zamanının bırakması (bekçi) veya bu bilinen sınırın THREAT_MODEL ve belgelerde açıkça yazılması. Okuyucu başına imleç sayfası ileri protokol değişikliğidir; yalnız not.
- `hostile_plugin_on_shared_memory` lossy durumlarında tüm kurbanların bitmesini doğrulasın.

**Bitti sayılır:** Lossy saldırılarda tüm kurbanlar biter; lossless DoS ya kapalı ya da belgeli; check yeşil.

**Kapsam dışı:** fuzz (03c), macOS/Windows (05).
