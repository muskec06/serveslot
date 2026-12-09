# 01b — C ve Python eklenti SDK'larında kayıpsız konular

**Amaç:** Masaüstü zincirinin C (invert) ve Python (posterize) aşamaları lossless konularda okuyucu imlecini yazar, yayıncı olarak yavaş okuyucuyu bekler.

**Önkoşul:** 01a.

**Oku:** crates/serveslot-sdk/src/ring.rs (lossless kısmı: `scan`, `wait_room`, `from_shared`, `Drop`), sdk/c/serveslot_plugin.h (`ssp__open`, `ssp_send`, `ssp_recv`), sdk/python/serveslot_plugin.py, serveslot_proto `layout` (imleç ofsetleri, `SIGNAL_OFF_*`).

**Yapılacaklar**
- C ve Python SDK: akış mesajındaki lossless/imleç bilgisini okur; abone imleci katılırken ve okudukça günceller, kapanışta bırakır; yayıncı en yavaş imleci bekler (zaman aşımıyla); Windows'ta serbest bırakma olayı.
- Testler: Rust yayıncı → C/Python abone ve C/Python yayıncı → Rust abone, lossless konuda kayıp 0 (sdk testleri veya tests/ altında).

**Bitti sayılır:** iki SDK lossless konuda kayıpsız; testler üç platform CI'da yeşil.

**Kapsam dışı:** Kıyas (01c).
