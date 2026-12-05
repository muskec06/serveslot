# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-2/05b macOS C/Python SDK.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-05 faz-2 ara](reports/2026-12-05-faz-2-ara.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 8 | aktif |
| 3 | Windows | — | bekliyor |

## Faz 2

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-macos-ortam](steps/faz-2/01-macos-ortam.md) | tamam | e2ef2f0 |
| [02a-platform-arayuzu-proto-sdk](steps/faz-2/02a-platform-arayuzu-proto-sdk.md) | tamam | 5db3ad6 |
| [02b-platform-arayuzu-cekirdek](steps/faz-2/02b-platform-arayuzu-cekirdek.md) | tamam | 07481fe |
| [03a-macos-bellek-ve-sinyal](steps/faz-2/03a-macos-bellek-ve-sinyal.md) | tamam | 40e6802 |
| [04-macos-sandbox](steps/faz-2/04-macos-sandbox.md) | tamam | 3b2b1a8 |
| [05-macos-sinirlar](steps/faz-2/05-macos-sinirlar.md) | tamam | 20a8f73 |
| [05b-macos-c-python-sdk](steps/faz-2/05b-macos-c-python-sdk.md) | bekliyor | |
| [06-macos-servis](steps/faz-2/06-macos-servis.md) | bekliyor | |
| [07-macos-kiyas](steps/faz-2/07-macos-kiyas.md) | bekliyor | |
| [08-faz2-kapisi](steps/faz-2/08-faz2-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)

## Devir notları (son 3)

### faz-2/05-macos-sinirlar — tamam (20a8f73)
- Ne var: core/src/platform/macos/limits.rs (`footprint` = proc_pid_rusage phys_footprint, `enforce` her tick'te sınır aşan grubu öldürür → `Exit::OutOfMemory`); Linux `enforce` boş; `limits::FALLBACK_NOTE`; serveslotd macOS'ta derlenir (soyut soket yalnız Linux); testlerde `alive` /proc yerine `ps`; C ABI testi cdylib'i her cargo düzeninde bulur; core/tests/limits.rs
- Sonraki adımın kullanacağı: CI adımı "Test crash isolation"; sdks testi (05b) hâlâ kırmızı
- Çalıştır: Actions "macos"; yerelde `cargo test -p serveslot-core --test limits`
- Ölçüm: macOS 15.8.2 arm64: smoke 3/3, embedded 4/4, runtime_update 1/1 (eklenti boşluğu 133 ms, debug, CI VM), limits 1/1 (results/2026-12-05-arm64-macos-limits.json)
- Karar: D-030 (macOS bellek sınırı çalışma zamanı denetimiyle; CPU sınırı yok)
- Açık: çalışma zamanı SIGKILL ile ölürse macOS'ta eklentiler yetim kalır (PDEATHSIG yok) → 06 launchd'de ele alınacak; tick aralığında aşım olabilir

### faz-2/04-macos-sandbox — tamam (3b2b1a8)
- Ne var: core/src/platform/seatbelt.rs (`profile`, `spellings`, `quote`; Linux'ta da birim testli), platform/macos/{sandbox.rs (`Support`, `Prepared::command` → sandbox-exec, `try_seatbelt`), child.rs, limits.rs (RLIMIT_DATA)}; `Support::{files,net,syscalls,warnings,json_fields}` iki platformda; `child::{cloexec_pipe, become_subreaper}`
- Sonraki adımın kullanacağı: macos/limits.rs (`detect`/`prepare`), macos/child.rs `ChildSetup::run` (ebeveyn ölümü izleme yok → 05)
- Çalıştır: Actions "macos" (workflow_dispatch dal için); yerelde `cargo clippy --target aarch64-apple-darwin -p serveslot-core --all-targets`
- Ölçüm: macOS 15.8.2 arm64: core lib 42, sandbox 4/4 (dosya EPERM, ağ reddi), bus 2/2 süreçler arası (results/2026-12-05-arm64-macos-sandbox.json)
- Karar: D-029 (sandbox-exec ile başlatma)
- Açık: Seatbelt/SBPL belgesiz ve sandbox-exec "deprecated" (risk); macOS'ta sistem çağrısı filtresi yok; devices.rs private_dev testi ve sdks testi macOS'ta kırmızı (05/05b); serveslotd macOS'ta derlenmiyor (06)

### faz-2/03a-macos-bellek-ve-sinyal — tamam (40e6802)
- Ne var: crates/serveslot-proto/src/platform/macos.rs (`STREAM`, `control_pair` + SO_NOSIGPIPE, `shared_memory`/`shared_memory_ro` POSIX shm, `wait`/`wake_all` `__ulock`); wire.rs akış çerçevesi (`recv_stream`, `recv_exact`); bus.rs başlığı eşlemeyle yazar; CI'da `cargo test -p serveslot-proto -p serveslot-sdk`
- Sonraki adımın kullanacağı: `serveslot_core::platform` için `macos/` (sandbox, limits, child) — çekirdek derlenince bus testleri macOS'ta
- Çalıştır: push main → Actions "macos"; yerelde `cargo check --target aarch64-apple-darwin -p serveslot-sdk`
- Ölçüm: macOS 15.8.2 arm64: proto 6, sdk 12+1 test yeşil (results/2026-12-05-arm64-macos-proto-sdk.json)
- Karar: 03 → 03a; C/Python SDK → 05b
- Açık: çekirdekte ayrıca devices.rs (openpt, ioctl genişliği), `pipe_with`, `set_child_subreaper` macOS'ta yok (CI açıklamaları)
