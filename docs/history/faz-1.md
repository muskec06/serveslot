

### faz-1/10b-faz1-kapisi — tamam (25456bb)
- Ne var: scripts/gate_faz1.py ölçüt 5 (serveslotd medya hattı) + 9 (journald kancası, kendini güncelleme); gate_faz0.py ölçüt 3 5 dönüşümlü tur (D-027); docs/steps/faz-2/01–08; rapor docs/reports/2026-12-05-faz-1-faz-sonu.md
- Sonraki adımın kullanacağı: .github/workflows/macos.yml + scripts/ci_build.py (crate başına derleme, hatalar GitHub açıklaması ve macos-build.json)
- Çalıştır: `sudo python3 scripts/gate_faz1.py --out results/<tarih>-x86-gate-faz1.json`
- Ölçüm: kapı 9/9 (x86 4 vCPU VM; results/2026-12-05-x86-gate-faz1-10b.json); ilk koşu 8/9 (Wasm 4 MiB 0.98×, tek tur)
- Karar: D-027, D-028 (kullanıcı: devam, macOS GitHub Actions'ta); D-026 lisans
- Açık: macOS hata listesi Actions açıklamalarından okunur (gh api check-runs/.../annotations)
