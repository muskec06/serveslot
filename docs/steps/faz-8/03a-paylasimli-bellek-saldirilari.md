# 03a — Paylaşımlı bellek protokolü saldırıları (saldırılar + bulgular)

**Amaç:** Kötü bir eklenti halka ve sinyal sayfası üzerinden çalışma zamanını, gömülü uygulamayı veya diğer eklentileri çökertemez ya da süresiz kilitleyemez. 03 üçe bölündü (03a saldırılar, 03b düzeltmeler, 03c fuzz).

**Önkoşul:** 01.

**Oku:** crates/serveslot-sdk/src/ring.rs, crates/serveslot-core/src/bus.rs, THREAT_MODEL.md (B5, B6).

**Yapılacaklar**
- Saldırgan kip: `serveslot-testee ringattack <kip> <konu>` (zero-waiters, cursors-low/free/high, spam-words, freeze, garbage-ring).
- Test: `sdks.rs` `hostile_plugin_on_shared_memory`; kurbanlar C, Python, Rust aboneleri; her durum 10 sn.
- Beklenen: hiçbir kurban çökmez (yeniden başlatma 0); takılmalar bulgu olarak kaydedilir.

**Bitti sayılır:** Çökme yok; bulgular results/ ve DECISIONS'ta; 03b/03c tanımlı.

**Kapsam dışı:** düzeltmeler (03b), fuzz (03c), macOS/Windows (05).
