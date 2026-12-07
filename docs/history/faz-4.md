

### faz-4/03a-linux-paketleri-deb — tamam (2ef675e)
- Ne var: scripts/package_linux.sh (tar.gz + deb, postinst/prerm/postrm, SHA256SUMS), scripts/linux_package_check.sh (11 denetim), linux.yml `package` + `package-check`
- Sonraki adımın kullanacağı: `bash scripts/package_linux.sh [--out dist] [--no-build]` → dist/serveslot_<v>_<debarch>.deb, serveslot-<v>-linux-<arch>.tar.gz
- Çalıştır: `bash scripts/package_linux.sh && sh scripts/linux_package_check.sh dist/serveslot_0.1.0_amd64.deb` (root, temiz konteyner)
- Ölçüm: deb 0,80 MB, tar.gz 1,12 MB; kur/çalıştır/kaldır debian:12, debian:13, ubuntu:24.04 yeşil (run 47841079247, results/2026-12-07-linux-paket.json)
- Karar: D-053 (debian:12'de derleme, statik kütüphane yok, servis kendiliğinden başlamaz)
- Açık: rpm, aarch64, imzalı SHA256SUMS → 03b; Ubuntu 22.04 desteklenmez
