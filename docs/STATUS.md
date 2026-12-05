# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-2/04 macOS sanal alanı (Seatbelt).
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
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
| [04-macos-sandbox](steps/faz-2/04-macos-sandbox.md) | bekliyor | |
| [05-macos-sinirlar](steps/faz-2/05-macos-sinirlar.md) | bekliyor | |
| [05b-macos-c-python-sdk](steps/faz-2/05b-macos-c-python-sdk.md) | bekliyor | |
| [06-macos-servis](steps/faz-2/06-macos-servis.md) | bekliyor | |
| [07-macos-kiyas](steps/faz-2/07-macos-kiyas.md) | bekliyor | |
| [08-faz2-kapisi](steps/faz-2/08-faz2-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-2/03a-macos-bellek-ve-sinyal — tamam (40e6802)
- Ne var: crates/serveslot-proto/src/platform/macos.rs (`STREAM`, `control_pair` + SO_NOSIGPIPE, `shared_memory`/`shared_memory_ro` POSIX shm, `wait`/`wake_all` `__ulock`); wire.rs akış çerçevesi (`recv_stream`, `recv_exact`); bus.rs başlığı eşlemeyle yazar; CI'da `cargo test -p serveslot-proto -p serveslot-sdk`
- Sonraki adımın kullanacağı: `serveslot_core::platform` için `macos/` (sandbox, limits, child) — çekirdek derlenince bus testleri macOS'ta
- Çalıştır: push main → Actions "macos"; yerelde `cargo check --target aarch64-apple-darwin -p serveslot-sdk`
- Ölçüm: macOS 15.8.2 arm64: proto 6, sdk 12+1 test yeşil (results/2026-12-05-arm64-macos-proto-sdk.json)
- Karar: 03 → 03a; C/Python SDK → 05b
- Açık: çekirdekte ayrıca devices.rs (openpt, ioctl genişliği), `pipe_with`, `set_child_subreaper` macOS'ta yok (CI açıklamaları)

### faz-2/02b-platform-arayuzu-cekirdek — tamam (07481fe)
- Ne var: crates/serveslot-core/src/platform/{mod.rs, linux/{child.rs, sandbox.rs, sandbox_tables.rs, limits.rs}}; child.rs: `ChildSetup`, `private_dev`, `probe_*`, `mark_inherited_cloexec`, `protect_from_oom_killer`, `reopen_read_only`; lib.rs `pub use platform::{limits, sandbox}`; sdk/sys.rs Linux dışı `Unsupported` taslakları
- Sonraki adımın kullanacağı: `platform/macos/` aynı adlarla (child, sandbox, limits) + proto `platform/macos.rs`
- Çalıştır: `bash scripts/check.sh`
- Ölçüm: yok (davranış değişmedi; sandbox ve smoke testleri yeşil)
- Karar: —
- Açık: `Isolation`/`Support` alanları Linux kavramları (landlock_abi, seccomp); macOS'ta karşılıkları 04'te

### faz-2/02a-platform-arayuzu-proto-sdk — tamam (5db3ad6)
- Ne var: crates/serveslot-proto/src/platform/{mod.rs, linux.rs} (`control_pair`, `SEND_FLAGS`, `RECV_FLAGS`, `shared_memory(name, len, fixed)`, `wait(word, expected, timeout)`, `wake_all(word)`); wire.rs, sdk ring.rs/devices.rs, core bus.rs/devices.rs bunları kullanır
- Sonraki adımın kullanacağı: aynı desen (`#[cfg(target_os)] mod linux; pub use linux::*;` + `compile_error!`) serveslot-core'da
- Çalıştır: `cargo check --target aarch64-apple-darwin -p serveslot-sdk` → tek açık hata
- Ölçüm: A/B yeni/eski: fanout K=4 1.15, 4 MB kayıpsız 1.01, medya hattı CPU 0.97 (gürültü içinde; x86 4 vCPU VM; results/2026-12-05-x86-platform-ab.json)
- Karar: adım 02, 02a/02b olarak bölündü
- Açık: macOS'ta SEQPACKET yok → 03'te `control_pair` akış + uzunluk çerçevesi gerektirir (wire.rs recv/send de etkilenir)
