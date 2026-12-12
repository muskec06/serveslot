# 02 — Rust SDK: ödünç API'si

**Amaç:** Rust eklentisi kaydı halkada yerinde yazar ve okur; ödünç süresi ve geçerliliği türle güvenceye alınır.

**Önkoşul:** 01.

**Oku:** crates/serveslot-sdk/src/ring.rs, SECURITY.md (S2: ödünç dilim düşman yayıncıda değişebilir).

**Yapılacaklar**
- `Publisher::loan(len) -> Loan` (`DerefMut<[u8]>`, `commit()`; düşerse yayınlanmaz), lossless'ta oda bekleme ve zaman aşımı `send` ile aynı.
- `Subscriber::borrow() -> Borrowed` (`Deref<[u8]>`, `intact()`: kayıplı konuda okuma sırasında üzerine yazıldı mı; lossless'ta imleç bırakılana kadar ilerlemez).
- `send_with`/`recv_with` bu türlerin üzerine kurulur (uyumluluk); belgeler ve örnek.
- Testler: yerinde yazılan kayıt kopyalı okuyucuda aynı; üzerine yazılan ödünç `intact() == false`; ödünç sırasında düşen eklenti imleci tutmaz.

**Bitti sayılır:** Testler yeşil; 01'in düzeneğinde Rust yerinde yol 01'de yazılan hedefi tutar.

**Kapsam dışı:** C/Python SDK.
