# Faz 2 — eski devir notları

### faz-2/01-macos-ortam — tamam (e2ef2f0)
- Ne var: .github/workflows/macos.yml (macos-15, push main), scripts/ci_build.py (crate başına derleme, hata açıklamaları, macos-build.json artefaktı); docs/plans/macos-kirilma.md (envanter)
- Sonraki adımın kullanacağı: yerelde `cargo check --target aarch64-apple-darwin -p <crate>`; CI sonucu `gh api repos/muskec06/serveslot/actions/runs/<id>/artifacts` → zip
- Çalıştır: push main → Actions "macos"; ya da workflow_dispatch
- Ölçüm: Darwin 24.6.0 arm64; 7/7 crate kırık, kök neden proto/wire.rs 3 hata (results/2026-12-05-arm64-macos-ortam.json)
- Karar: —
- Açık: macOS AF_UNIX'te SOCK_SEQPACKET yok (kontrol kanalı çerçevesi değişmeli); Node 20 eylem uyarısı (checkout@v4)

### faz-2/02a-platform-arayuzu-proto-sdk — tamam (5db3ad6)
- Ne var: crates/serveslot-proto/src/platform/{mod.rs, linux.rs} (`control_pair`, `SEND_FLAGS`, `RECV_FLAGS`, `shared_memory(name, len, fixed)`, `wait(word, expected, timeout)`, `wake_all(word)`); wire.rs, sdk ring.rs/devices.rs, core bus.rs/devices.rs bunları kullanır
- Sonraki adımın kullanacağı: aynı desen (`#[cfg(target_os)] mod linux; pub use linux::*;` + `compile_error!`) serveslot-core'da
- Çalıştır: `cargo check --target aarch64-apple-darwin -p serveslot-sdk` → tek açık hata
- Ölçüm: A/B yeni/eski: fanout K=4 1.15, 4 MB kayıpsız 1.01, medya hattı CPU 0.97 (gürültü içinde; x86 4 vCPU VM; results/2026-12-05-x86-platform-ab.json)
- Karar: adım 02, 02a/02b olarak bölündü
- Açık: macOS'ta SEQPACKET yok → 03'te `control_pair` akış + uzunluk çerçevesi gerektirir (wire.rs recv/send de etkilenir)
