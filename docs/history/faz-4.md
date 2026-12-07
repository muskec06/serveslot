# Faz 4 — eski devir notları

### faz-3/08a-windows-64k — tamam (c6ca2e9)
- Ne var: proto windows.rs `wait` engellemeden önce 1000 yoklama (`SERVESLOT_WAIT_SPIN`), son beklemesi zaman aşan iş parçacığı yoklamaz; `wait_stats()` sayaçları; bench `wait-stats` iletimi; windows.yml girdileri `exp`, `gate`, `quick`
- Sonraki adımın kullanacağı: Faz 3 kapandı; sonraki faz tanımlı değil (PROJECT.md 0–3)
- Çalıştır: Actions "windows" gate=true
- Ölçüm: EPYC 9V74 64 KiB en iyi halka 4,3–6,8 → 17,7–38,1 GB/s, AF_UNIX 6,3–11,5 (16/16 tur, run 47814959386); kapı 9/9 EPYC 9V45 (run 47808864554); boşta 1,1 M çevrim/s (results/2026-12-07-x86-win-{64k-spin,64k-spin-default,uyandirma-spin}.json, x86-gate-faz3-c.json)
- Karar: D-048 (yoklama), D-049 (kapı geçti)
- Açık: 9V74'te tam kapı koşusu yapılmadı (yalnız 64 KiB ölçütü 8 işlik deneyle); Docker/Linux konteyneri ölçülemedi; dağıtım K=2 düşüşü

### faz-4/01-surum-politikasi — tamam (20571ed)
- Ne var: Cargo.toml sürüm 0.1.0, rust-version 1.85; CHANGELOG.md; docs/VERSIONING.md (semver, protokol/C ABI/manifest/paket kuralları); C `SSP_VERSION`, Python `__version__`; crates/serveslot-sdk/tests/version.rs; .github/workflows/linux.yml (MSRV derleme)
- Sonraki adımın kullanacağı: `serveslot_sdk::version()`; ürün crate'leri = proto, sdk, core, serveslotd, serveslot, stage (bench hariç)
- Çalıştır: `cargo +1.85 build -p serveslotd` · Actions "linux"
- Ölçüm: MSRV 1.85 (1.84 bağımlılık manifestini okuyamaz; 1.85 Linux, Windows, macOS hedeflerinde check yeşil, bu VM)
- Karar: D-051
- Açık: aarch64 Linux sınanmadı (CHANGELOG'da yazıyor; 03'te CI'a girecek)
