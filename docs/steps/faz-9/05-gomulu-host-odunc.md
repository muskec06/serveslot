# 05 — Gömülü host ve C ABI: ödünç uçları

**Amaç:** Gömülü kipte uygulama da kaydı kopyalamadan yayınlar ve okur.

**Önkoşul:** 02.

**Oku:** crates/serveslot/src/lib.rs, crates/serveslot/src/ffi.rs, crates/serveslot/include/serveslot.h, docs/EMBEDDING.md.

**Yapılacaklar**
- Rust host: `publisher.loan`, `subscriber.borrow` (02'nin türleri).
- C ABI: `serveslot_publish_begin/commit`, `serveslot_recv_begin/end`; serveslot.h ve EMBEDDING.md.
- Test: gömülü host ile eklenti arasında ödünçle 1 MB kayıt, kayıpsız konu.

**Bitti sayılır:** embedded.rs testleri üç platformda yeşil.

**Kapsam dışı:** Zincir ölçümleri (06).
