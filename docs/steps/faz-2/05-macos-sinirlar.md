# 05 — macOS'ta kaynak sınırları ve çökme izolasyonu

**Amaç:** cgroup olmadan bellek/CPU sınırı ve "yalnız çöken yeniden başlar" garantisi.

**Önkoşul:** 04.

**Oku:** crates/serveslot-core/src/platform/linux/limits.rs; crates/serveslotd/tests/smoke.rs.

**Yapılacaklar**
- RLIMIT tabanlı yedek (bugün cgroup v1'de kullanılan yol) macOS'ta; CPU için `setpriority`/`task_policy` ne verirse.
- smoke testi (yalnız öldürülen eklenti yeniden başlar) ve gömülü kip testi macOS'ta yeşil.

**Bitti sayılır:** smoke ve embedded testleri macOS'ta yeşil; sınırların macOS'taki kapsamı belgede.

**Kapsam dışı:** launchd.
