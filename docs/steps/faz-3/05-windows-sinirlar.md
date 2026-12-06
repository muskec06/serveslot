# 05 — Windows: sınırlar ve yetim eklenti

**Amaç:** `memory_mb` ve `cpu_percent` Job nesnesiyle; çalışma zamanı ölünce eklentiler de ölür (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`).

**Önkoşul:** 02c.

**Oku:** crates/serveslot-core/src/platform/macos/limits.rs; tests/limits.rs.

**Yapılacaklar**
- Eklenti başına job: bellek sınırı (aşımda `Exit::OutOfMemory`), CPU oranı (`JOB_OBJECT_CPU_RATE_CONTROL`).
- Yetim önleme job ile; macOS'taki `record_plugin`/`stop_leftover` Windows'ta boş.
- limits testi; MANIFEST.md Windows notu.

**Bitti sayılır:** limits ve smoke testleri Windows CI'da yeşil.

**Kapsam dışı:** Servis (06).
