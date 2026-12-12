# 01 — Kopyasız yol: ölçüm tabanı

**Amaç:** Her SDK'nın bugünkü yayınla/al maliyeti büyük kayıtta ölçülür; Faz 9 hedefleri sayıya bağlanır.

**Önkoşul:** Faz 8 kapısı (D-100), kullanıcı kararı D-101.

**Oku:** crates/serveslot-sdk/src/ring.rs (`send`, `send_with`, `recv_with`), sdk/c/serveslot_plugin.h (`ssp_send`, `ssp_recv`), sdk/python/serveslot_plugin.py (`send`, `recv`), scripts/desktop_bench.py.

**Yapılacaklar**
- Kıyas betiği (scripts/zero_copy_bench.py): kayıt 64 KB, 1 MB, 4 MB; Rust kopyalı (`send`/`recv`) ile yerinde (`send_with`/`recv_with`), C ve Python kopyalı yol; kayıt başına CPU ve verim.
- Aynı iş Unix soket üzerinden (taban); ayar farkları belgelenir.
- x86 ve arm64 CI koşucularında koşar; mümkünse EPYC 7763 koşucusu ayrıca not edilir.

**Bitti sayılır:** results/<tarih>-*-kopyasiz-taban.json; 02–06'nın hedefleri (ör. yerinde yol kopyalının en az N katı) sayıyla adım dosyalarına yazıldı.

**Kapsam dışı:** API değişikliği.
