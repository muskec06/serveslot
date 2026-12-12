# 02 — Rust SDK: ödünç API'si

**Amaç:** Rust eklentisi kaydı halkada yerinde yazar ve okur; ödünç süresi ve geçerliliği türle güvenceye alınır.

**Önkoşul:** 01.

**Oku:** crates/serveslot-sdk/src/ring.rs, SECURITY.md (S2: ödünç dilim düşman yayıncıda değişebilir).

**Yapılacaklar**
- `Publisher::loan(len) -> Loan` (`DerefMut<[u8]>`, `commit()`; düşerse yayınlanmaz), lossless'ta oda bekleme ve zaman aşımı `send` ile aynı.
- `Subscriber::borrow() -> Borrowed` (`Deref<[u8]>`, `intact()`: kayıplı konuda okuma sırasında üzerine yazıldı mı; lossless'ta imleç bırakılana kadar ilerlemez).
- `send_with`/`recv_with` bu türlerin üzerine kurulur (uyumluluk); belgeler ve örnek.
- Testler: yerinde yazılan kayıt kopyalı okuyucuda aynı; üzerine yazılan ödünç `intact() == false`; ödünç sırasında düşen eklenti imleci tutmaz.

**Bitti sayılır:** Testler yeşil; `scripts/zero_copy_bench.py` ödünç yolu (`rust-loan`) 1 MB ve 4 MB'ta iki mimaride `rust-inplace`'in ≥0,95'i ve `rust-copy`'nin ≥1,5 katı verimde (01 tabanı: 1,67–2,31×, results/2026-12-12-*-kopyasiz-taban.json).

**Kapsam dışı:** C/Python SDK.
