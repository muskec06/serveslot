# 03 — C SDK: ödünç API'si

**Amaç:** C eklentisi kaydı kopyalamadan yazar ve okur.

**Önkoşul:** 02.

**Oku:** sdk/c/serveslot_plugin.h, crates/serveslot-core/tests/sdks.rs (C kurbanları), crates/serveslot-stage/tests/polyglot.rs.

**Yapılacaklar**
- `ssp_send_begin(t, len, &ptr)` / `ssp_send_commit(t)` / `ssp_send_abort(t)`; `ssp_recv_begin(t, &ptr, &len, timeout_ms)` / `ssp_recv_end(t)` (dönüş: bütünlük, `intact` karşılığı).
- Linux, macOS ve Windows'ta aynı başlık; 64 bit boyut ve taşma denetimi (S6) korunur.
- Saldırı takımı (sdks.rs `hostile_plugin_on_shared_memory`) C kurbanını ödünç yoluyla da koşar.

**Bitti sayılır:** Üç platformda testler yeşil; `c-inplace` 1 MB ve 4 MB'ta iki mimaride `c-copy`'nin ≥1,5 katı verimde ve ≤0,6 katı CPU'da (01: c-copy 12,1–12,4 GB/sn 1 MB'ta; Rust kopyasız/kopyalı CPU oranı 0,32–0,47).

**Kapsam dışı:** Python.
