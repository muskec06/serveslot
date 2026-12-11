# 05a — Paylaşımlı bellek saldırıları macOS ve Windows'ta

**Amaç:** 03'teki paylaşımlı bellek saldırı takımı macOS ve Windows'ta da koşar; Python SDK'nın bekleyen sayacı başka okuyucunun sayımını bozmaz.

**Önkoşul:** 03d, 04.

**Oku:** crates/serveslot-core/tests/sdks.rs (`attack`), testee `ringattack`, sdk/python/serveslot_plugin.py.

**Yapılacaklar**
- `ringattack` SDK'nın `Mapping`'i ile (Unix + Windows; Windows'ta uyandırma olayı kaydedilir); `hostile_plugin_on_shared_memory` tüm platformlarda.
- Python bekleyen sayacı: atomik ekleme (Linux FUTEX_WAKE_OP, macOS OSAtomicAdd32Barrier) ya da hiç yazmamak, ölçülerek seçilir.
- Sonuç results/'ta; CI'da üç platform yeşil.

**Bitti sayılır:** Saldırı testi Linux, macOS ve Windows CI'da yeşil; Python sayacında kayıp güncelleme 0 (ölçüm).

**Kapsam dışı:** Platform sandbox yoklamaları (05b).
