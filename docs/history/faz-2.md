# Faz 2 — eski devir notları

### faz-2/01-macos-ortam — tamam (e2ef2f0)
- Ne var: .github/workflows/macos.yml (macos-15, push main), scripts/ci_build.py (crate başına derleme, hata açıklamaları, macos-build.json artefaktı); docs/plans/macos-kirilma.md (envanter)
- Sonraki adımın kullanacağı: yerelde `cargo check --target aarch64-apple-darwin -p <crate>`; CI sonucu `gh api repos/muskec06/serveslot/actions/runs/<id>/artifacts` → zip
- Çalıştır: push main → Actions "macos"; ya da workflow_dispatch
- Ölçüm: Darwin 24.6.0 arm64; 7/7 crate kırık, kök neden proto/wire.rs 3 hata (results/2026-12-05-arm64-macos-ortam.json)
- Karar: —
- Açık: macOS AF_UNIX'te SOCK_SEQPACKET yok (kontrol kanalı çerçevesi değişmeli); Node 20 eylem uyarısı (checkout@v4)
