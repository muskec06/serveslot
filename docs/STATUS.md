# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-2/02b platform arayüzü: çekirdek.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-05 faz-1 faz sonu](reports/2026-12-05-faz-1-faz-sonu.md)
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
| [02b-platform-arayuzu-cekirdek](steps/faz-2/02b-platform-arayuzu-cekirdek.md) | bekliyor | |
| [03-macos-bellek-ve-sinyal](steps/faz-2/03-macos-bellek-ve-sinyal.md) | bekliyor | |
| [04-macos-sandbox](steps/faz-2/04-macos-sandbox.md) | bekliyor | |
| [05-macos-sinirlar](steps/faz-2/05-macos-sinirlar.md) | bekliyor | |
| [06-macos-servis](steps/faz-2/06-macos-servis.md) | bekliyor | |
| [07-macos-kiyas](steps/faz-2/07-macos-kiyas.md) | bekliyor | |
| [08-faz2-kapisi](steps/faz-2/08-faz2-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-2/02a-platform-arayuzu-proto-sdk — tamam (5db3ad6)
- Ne var: crates/serveslot-proto/src/platform/{mod.rs, linux.rs} (`control_pair`, `SEND_FLAGS`, `RECV_FLAGS`, `shared_memory(name, len, fixed)`, `wait(word, expected, timeout)`, `wake_all(word)`); wire.rs, sdk ring.rs/devices.rs, core bus.rs/devices.rs bunları kullanır
- Sonraki adımın kullanacağı: aynı desen (`#[cfg(target_os)] mod linux; pub use linux::*;` + `compile_error!`) serveslot-core'da
- Çalıştır: `cargo check --target aarch64-apple-darwin -p serveslot-sdk` → tek açık hata
- Ölçüm: A/B yeni/eski: fanout K=4 1.15, 4 MB kayıpsız 1.01, medya hattı CPU 0.97 (gürültü içinde; x86 4 vCPU VM; results/2026-12-05-x86-platform-ab.json)
- Karar: adım 02, 02a/02b olarak bölündü
- Açık: macOS'ta SEQPACKET yok → 03'te `control_pair` akış + uzunluk çerçevesi gerektirir (wire.rs recv/send de etkilenir)

### faz-2/01-macos-ortam — tamam (e2ef2f0)
- Ne var: .github/workflows/macos.yml (macos-15, push main), scripts/ci_build.py (crate başına derleme, hata açıklamaları, macos-build.json artefaktı); docs/plans/macos-kirilma.md (envanter)
- Sonraki adımın kullanacağı: yerelde `cargo check --target aarch64-apple-darwin -p <crate>`; CI sonucu `gh api repos/muskec06/serveslot/actions/runs/<id>/artifacts` → zip
- Çalıştır: push main → Actions "macos"; ya da workflow_dispatch
- Ölçüm: Darwin 24.6.0 arm64; 7/7 crate kırık, kök neden proto/wire.rs 3 hata (results/2026-12-05-arm64-macos-ortam.json)
- Karar: —
- Açık: macOS AF_UNIX'te SOCK_SEQPACKET yok (kontrol kanalı çerçevesi değişmeli); Node 20 eylem uyarısı (checkout@v4)

### faz-1/10b-faz1-kapisi — tamam (25456bb)
- Ne var: scripts/gate_faz1.py ölçüt 5 (serveslotd medya hattı) + 9 (journald kancası, kendini güncelleme); gate_faz0.py ölçüt 3 5 dönüşümlü tur (D-027); docs/steps/faz-2/01–08; rapor docs/reports/2026-12-05-faz-1-faz-sonu.md
- Sonraki adımın kullanacağı: .github/workflows/macos.yml + scripts/ci_build.py (crate başına derleme, hatalar GitHub açıklaması ve macos-build.json)
- Çalıştır: `sudo python3 scripts/gate_faz1.py --out results/<tarih>-x86-gate-faz1.json`
- Ölçüm: kapı 9/9 (x86 4 vCPU VM; results/2026-12-05-x86-gate-faz1-10b.json); ilk koşu 8/9 (Wasm 4 MiB 0.98×, tek tur)
- Karar: D-027, D-028 (kullanıcı: devam, macOS GitHub Actions'ta); D-026 lisans
- Açık: macOS hata listesi Actions açıklamalarından okunur (gh api check-runs/.../annotations)
