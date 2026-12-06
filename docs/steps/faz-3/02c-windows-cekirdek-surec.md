# 02c — Windows: çekirdekte süreç başlatma

**Amaç:** `platform::{child, sandbox, limits}` için Windows modülü: eklenti `CreateProcessW` ile başlar, handle'lar yalnız ona miras verilir (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), çıkış kodu ve yeniden başlatma çalışır.

**Önkoşul:** 02a, 02b.

**Oku:** crates/serveslot-core/src/platform/macos/child.rs (karşılık); supervisor.rs (`spawn`, `on_exit`).

**Yapılacaklar**
- Süreç başlatma, ortam, çalışma dizini, günlük boruları; sinyal yerine `TerminateProcess`/job ile durdurma.
- Supervisor'daki Unix varsayımları (pid grubu, waitpid) arayüz arkasına.
- serveslotd ve gömülü kip Windows'ta derlenir; smoke ve embedded testleri.

**Bitti sayılır:** Windows CI'da smoke (çökme izolasyonu) ve embedded yeşil.

**Kapsam dışı:** Sanal alan (04), sınırlar (05), servis (06).
