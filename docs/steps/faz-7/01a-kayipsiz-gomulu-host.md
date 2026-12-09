# 01a — Kayıpsız konular gömülü host'ta (Rust + C ABI)

**Amaç:** Aşırı yükte kayıplı halka önceki aşamanın işini boşa harcatıyor (D-070: 1000 istekte soket 405/sn, paylaşımlı bellek 318–331/sn). İlk parça: gömülü uygulama lossless konu yayınlayabilir ve okuyabilir; geri basınç uygulamaya kadar gelir.

**Önkoşul:** Faz 6 kapısı.

**Oku:** crates/serveslot/src/lib.rs (`TopicInfo.cursor`, `publisher`, `subscriber`), crates/serveslot-core/src/bus.rs, crates/serveslot/src/ffi.rs.

**Yapılacaklar**
- Uygulamanın yayınladığı konu lossless olabilir (`HostBuilder::lossless`); her lossless konuda uygulamaya bir okuyucu yuvası ayrılır, ikinci okuyucu reddedilir.
- C ABI: `serveslot_start_lossless`, `serveslot_publisher_set_timeout`, dolu zincirde `serveslot_publish` 1 döner.
- Testler: uygulama → eklenti → uygulama zincirinde geri basınç ve kayıpsız sıra (Rust ve C ABI).

**Bitti sayılır:** testler yeşil; EMBEDDING.md'de anlatıldı; karar DECISIONS'ta.

**Kapsam dışı:** C/Python eklenti SDK'ları (01b), kıyas (01c).
