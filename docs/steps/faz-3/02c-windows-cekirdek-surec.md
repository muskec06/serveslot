# 02c — Windows: çekirdekte süreç başlatma

**Amaç:** `platform::{child, sandbox, limits}` için Windows modülü: eklenti `CreateProcessW` ile başlar, handle'lar yalnız ona miras verilir (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), çıkış kodu ve yeniden başlatma çalışır.

**Önkoşul:** 02a, 02b.

**Oku:** crates/serveslot-core/src/platform/macos/child.rs (karşılık); supervisor.rs (`spawn`, `on_exit`).

**Yapılacaklar**
- Süreç başlatma, ortam, çalışma dizini, günlük boruları; sinyal yerine Job nesnesiyle durdurma.
- Supervisor'daki Unix varsayımları (pid grubu, waitpid) `platform::Group` arayüzü arkasına.
- serveslot-core kütüphanesi Windows'ta derlenir; çekirdek birim testleri ve bus testi (gerçek supervisor + testee) Windows CI'da.

**Bitti sayılır:** Windows CI'da `cargo test -p serveslot-core --lib --test bus` yeşil (çöken abone yalnız kendisi yeniden başlar).

**Kapsam dışı:** serveslotd, gömülü kip, smoke/embedded testleri (02d); sanal alan (04), sınırlar (05), servis (06).
