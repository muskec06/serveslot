# 03 — macOS'ta paylaşımlı bellek, fd geçişi ve uyandırma

**Amaç:** Halka ve kontrol kanalı macOS'ta çalışsın.

**Önkoşul:** 02a, 02b.

**Oku:** crates/serveslot-sdk/src/{map.rs, ring.rs}; crates/serveslot-proto/src/wire.rs.

**Yapılacaklar**
- memfd yerine `shm_open` + `ftruncate` + `mmap` (ad hemen `shm_unlink`); fd'ler SCM_RIGHTS ile geçer (yetki = fd ilkesi korunur).
- futex yerine `os_sync_wait_on_address`/`os_sync_wake_by_address_*` (macOS 14.4+); daha eskisi için `__ulock_wait` yedeği, seçim çalışma anında.
- SDK testleri (ring, kayıpsız konu) macOS'ta yeşil.

**Bitti sayılır:** serveslot-sdk ve serveslot-core bus testleri macOS'ta yeşil; Linux'ta check.sh yeşil.

**Kapsam dışı:** Sanal alan ve sınırlar.
