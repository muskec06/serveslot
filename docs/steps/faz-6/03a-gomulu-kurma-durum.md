# 03a — Gömülü kip: kurma, kaldırma, durum

**Amaç:** Bir uygulamaya gömülü `serveslot::Host` çalışırken imzalı paket kurar/kaldırır, durum verir; uygulama SIGKILL ile ölünce eklentiler de ölür.

**Önkoşul:** 01.

**Oku:** docs/EMBEDDING.md, crates/serveslot/src/, examples/embedding/app.c.

**Yapılacaklar**
- `Host::install(package, trust)` / `Host::remove(name)` ve `Host::status()` (Rust + C ABI; `SERVESLOT_ABI_VERSION` kuralı, VERSIONING.md).
- Uygulama SIGKILL ile ölünce eklentiler de ölür (PR_SET_PDEATHSIG); testi var.
- C ve Rust örnekleri belgede çalışır (doc_check).

**Bitti sayılır:** testler ve belge denetimi yeşil.

**Kapsam dışı:** Gömülü dayanıklılık koşusu (03b), GUI örnek uygulama (04).
