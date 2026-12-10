# 03c — Halka başlığı fuzz hedefi

**Amaç:** Okuyucu tarafının çöp halka/sinyal sayfasında çökmediğini ve sınır dışına okumadığını rastgele girdiyle sınamak.

**Önkoşul:** 03b.

**Oku:** crates/serveslot-sdk/src/ring.rs, crates/serveslot-core/tests/fuzz.rs (mevcut düzen).

**Yapılacaklar**
- Bağımlılık eklemeden (std tabanlı rastgele) halka + sinyal sayfası fuzz hedefi; Rust okuyucusu ve C ABI okuyucusu.
- CI'da kısa tur; yerelde 30 dk uzun tur, sonuç results/'a.

**Bitti sayılır:** 30 dk bulgusuz; check yeşil.

**Kapsam dışı:** macOS/Windows (05).
