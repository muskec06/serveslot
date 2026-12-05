# 03a — macOS'ta paylaşımlı bellek, fd geçişi ve uyandırma (proto + Rust SDK)

**Amaç:** Halka ve kontrol kanalı macOS'ta çalışsın.

**Önkoşul:** 02a, 02b.

**Oku:** crates/serveslot-sdk/src/{map.rs, ring.rs}; crates/serveslot-proto/src/wire.rs.

**Yapılacaklar**
- macOS AF_UNIX'te SOCK_SEQPACKET yok: akış soketi + mevcut 4 baytlık uzunluk öneki; fd'ler ilk baytlarla gelir.
- memfd yerine `shm_open` + `ftruncate` + `mmap` (ad hemen `shm_unlink`); fd'ler SCM_RIGHTS ile geçer (yetki = fd ilkesi korunur).
- futex yerine `os_sync_wait_on_address`/`os_sync_wake_by_address_*` (macOS 14.4+); daha eskisi için `__ulock_wait` yedeği, seçim çalışma anında.
- SDK testleri (ring, kayıpsız konu) macOS'ta yeşil.

**Bitti sayılır:** serveslot-proto ve serveslot-sdk testleri macOS'ta (CI) yeşil; Linux'ta check.sh yeşil. (serveslot-core bus testleri çekirdek macOS'ta derlenince, 05'te.)

**Kapsam dışı:** Sanal alan ve sınırlar.
