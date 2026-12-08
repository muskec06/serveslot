# 03 — Gömülü kip sağlamlığı

**Amaç:** Bir uygulamaya gömülü `serveslot::Host` üretim düzeyinde: çalışırken imzalı paket kurma/kaldırma, durum sorgusu, uzun koşuda sızıntı yok, uygulama kapanırken eklenti kalmaz.

**Önkoşul:** 01.

**Oku:** docs/EMBEDDING.md, crates/serveslot/src/, examples/embedding/app.c, scripts/soak.py.

**Yapılacaklar**
- `Host::install(package)` / `Host::remove(name)` ve `Host::status()` (Rust + C ABI; `SERVESLOT_ABI_VERSION` kuralı, VERSIONING.md).
- Gömülü dayanıklılık: soak.py'nin gömülü kipi (uygulama yayıncı, eklentiler abone; öldürme + paket döngüsü), 30 dk CI'da.
- Uygulama SIGKILL ile ölünce eklentiler de ölür (PR_SET_PDEATHSIG veya süreç grubu); testi var.

**Bitti sayılır:** gömülü dayanıklılık ölçütleri yeşil; C ve Rust örnekleri belgede çalışır.

**Kapsam dışı:** GUI örnek uygulama (04).
