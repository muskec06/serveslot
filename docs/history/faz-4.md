

### faz-4/03b-linux-paketleri-rpm-arm — tamam (0f97ca7)
- Ne var: package_linux.sh `.rpm` (rpmbuild, /usr/lib64) ve `--sign`; core sign.rs `sign_release`/`verify_release`; serveslotd `sign-sums`/`verify-sums` (tests/release_sums.rs); linux.yml x86_64 + aarch64 (ubuntu-24.04-arm)
- Sonraki adımın kullanacağı: `serveslotd sign-sums <SHA256SUMS> --sign <key>` → `<SHA256SUMS>.sig`; 04/05 aynı biçimi kullanır
- Çalıştır: `bash scripts/package_linux.sh --sign k.key && serveslotd verify-sums dist/SHA256SUMS-linux-x86_64 --trust <dir>`
- Ölçüm: x86_64 deb/rpm/tar.gz 0,81/1,12/1,12 MB, aarch64 0,68/1,04/1,04 MB; 2 mimari × 5 imajda (debian:12/13, ubuntu:24.04, fedora:42, almalinux:10) kur/çalıştır/kaldır yeşil (run 47847668673, results/2026-12-07-linux-paket.json)
- Karar: D-054 (rpm yolları, sürüm-özeti imza alanı, CI geçici anahtar)
- Açık: aarch64'te yalnız paket sınaması (test takımı x86_64); konteynerde systemd yok, birim gerçek açılışta sınanmadı
