# 03 — C SDK: ödünç API'si

**Amaç:** C eklentisi kaydı kopyalamadan yazar ve okur.

**Önkoşul:** 02.

**Oku:** sdk/c/serveslot_plugin.h, crates/serveslot-core/tests/sdks.rs (C kurbanları), crates/serveslot-stage/tests/polyglot.rs.

**Yapılacaklar**
- `ssp_send_begin(t, len, &ptr)` / `ssp_send_commit(t)` / `ssp_send_abort(t)`; `ssp_recv_begin(t, &ptr, &len, timeout_ms)` / `ssp_recv_end(t)` (dönüş: bütünlük, `intact` karşılığı).
- Linux, macOS ve Windows'ta aynı başlık; 64 bit boyut ve taşma denetimi (S6) korunur.
- Saldırı takımı (sdks.rs `hostile_plugin_on_shared_memory`) C kurbanını ödünç yoluyla da koşar.

**Bitti sayılır:** Üç platformda testler yeşil; C yerinde yol 01 hedefini tutar.

**Kapsam dışı:** Python.
