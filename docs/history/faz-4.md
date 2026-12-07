

### faz-4/06-yayin-hatti — tamam (54cd680)
- Ne var: .github/workflows/release.yml (`v*` etiketi veya elle `tag` girdisi → 2 mimari × 2 derleme → `reproducible` → 10 kurulum sınaması → `draft`); package_linux.sh SOURCE_DATE_EPOCH ile tekrar üretilebilir; packaging/release-keys/README.md
- Sonraki adımın kullanacağı: taslak Release dosya adları `serveslot_<v>_<debarch>.deb`, `serveslot-<v>-1.<arch>.rpm`, `serveslot-<v>-linux-<arch>.tar.gz`, `SHA256SUMS-linux-<arch>[.sig]`
- Çalıştır: Actions "release", tag=v0.1.0-rc.1 (git etiketi oluşmaz)
- Ölçüm: x86_64 ve aarch64'te iki bağımsız derlemenin paket özetleri aynı; 10/10 kurulum yeşil; taslak v0.1.0-rc.1, 8 dosya (run 47854234979, results/2026-12-07-yayin-hatti.json)
- Karar: D-055 (macOS/Windows ertelendi; taslak, etiketsiz elle koşu, tekrar üretilebilirlik zorunlu)
- Açık: SERVESLOT_RELEASE_KEY tanımlı değil → taslak imzasız (anahtar kullanıcıda; packaging/release-keys/README.md)
