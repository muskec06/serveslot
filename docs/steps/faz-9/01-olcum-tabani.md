# 01 — Kopyasız yol: ölçüm tabanı

**Amaç:** Her SDK'nın bugünkü yayınla/al maliyeti büyük kayıtta ölçülür; Faz 9 hedefleri sayıya bağlanır.

**Önkoşul:** Faz 8 kapısı (D-100), kullanıcı kararı D-101.

**Oku:** crates/serveslot-sdk/src/ring.rs (`send`, `send_with`, `recv_with`), sdk/c/serveslot_plugin.h (`ssp_send`, `ssp_recv`), sdk/python/serveslot_plugin.py (`send`, `recv`), scripts/desktop_bench.py.

**Yapılacaklar**
- Kıyas betiği (scripts/zero_copy_bench.py): kayıt 64 KB, 1 MB, 4 MB; Rust kopyalı (`send`/`recv`) ile yerinde (`send_with`/`recv_with`), C ve Python kopyalı yol; kayıt başına CPU ve verim.
- Aynı iş Unix soket üzerinden (taban); ayar farkları belgelenir.
- x86 ve arm64 CI koşucularında koşar; mümkünse EPYC 7763 koşucusu ayrıca not edilir.

**Bitti sayılır:** results/<tarih>-*-kopyasiz-taban.json; 02–06'nın hedefleri (ör. yerinde yol kopyalının en az N katı) sayıyla adım dosyalarına yazıldı.

**Sonuç (2026-12-12):** EPYC 7763 / arm64 (CI, 4 vCPU): Rust yerinde/kopyalı verim 2,05–2,31× / 1,59–1,76×, CPU 0,32–0,49× / 0,45–0,64×; Rust yerinde/soket 3,76–7,54× / 3,53–4,40×; C kopyalı en yavaş kopyalı yol (1 MB 12,1–12,4 GB/sn). Hedefler 02–06'ya yazıldı (D-102).

**Kapsam dışı:** API değişikliği.
