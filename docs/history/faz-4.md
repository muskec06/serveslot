

### faz-4/07-kurulum-belgeleri — tamam (c2952eb, düzeltme e1fc27e)
- Ne var: docs/INSTALL.md (özet, kurulum, ilk eklenti, yükseltme, kaldırma); scripts/install_doc_check.sh (`<!-- install-check all|deb|rpm [expect=] -->` bloklarını root olarak koşar); README "Quick start (Linux)", başarım iddiaları BENCHMARKS'a bağlı; linux.yml ve release.yml'da sınama
- Sonraki adımın kullanacağı: `sh scripts/install_doc_check.sh deb|rpm <paket klasörü>`
- Çalıştır: temiz konteynerde root: `sh scripts/install_doc_check.sh deb dist`
- Ölçüm: 2 mimari × 5 imajda 7/7 blok yeşil (run 47860422186); doc_check.py 3/3 (yerel); results/2026-12-07-kurulum-belgesi.json
- Bulgu: ilk koşuda `SHA256SUMS-linux-*` .sig'i de yakaladı (10/10 kırmızı) → `$(uname -m)`
- Açık: systemctl blokları ve iki sürüm arası yükseltme sınanmadı (konteynerde systemd yok; tek sürüm var)

### faz-4/08a-faz4-kapisi — tamam (70e5113, düzeltmeler 5d14cd0, 2c5dc4f)
- Ne var: scripts/gate_faz4.py (9 ölçüt, 10 satır: özet/imza, kurulum, C+Python+Rust zinciri, systemd, çökme izolasyonu, imzalı kurulum+geri alma+ret, purge, lisans, belgeler); release.yml `gate` işi (systemd'li koşucu, `gate_only`)
- Sonraki adımın kullanacağı: Actions "release" tag=v0.1.0-rc.1 gate_only=true
- Çalıştır: `python3 scripts/gate_faz4.py --pkg <taslak dosyaları> --stage target/release/serveslot-stage` (sudo'lu, systemd'li temiz makine)
- Ölçüm: 10/10 x86_64 (Xeon 6975P-C, Ubuntu 24.04) ve 10/10 aarch64 (Ubuntu 24.04, Azure) (run 47879204418; results/2026-12-07-{x86,arm64}-gate-faz4.json)
- Bulgu: ilk iki koşuda kapı hataları: ilk kurulum update.json yazmaz; belge sınaması iki mimarinin dosyalarıyla koşmuştu; nobody'nin /proc/<pid>/exe'si okunmaz
- Açık: taslak imzasız (anahtar kullanıcıda); Faz 0–1 kapıları ve faz raporu 08b'de

### faz-4/08b-faz4-kapanis — tamam (56b669e)
- Ne var: Faz 0 (6/6) ve Faz 1 (9/9) kapıları bu sürümle yeniden geçti; faz sonu raporu
- Sonraki adımın kullanacağı: Faz 5 tanımlı değil; kullanıcı kararı
- Çalıştır: `sudo python3 scripts/gate_faz0.py`, `sudo python3 scripts/gate_faz1.py`
- Ölçüm: Xeon @2.30GHz 4 çekirdek VM (results/2026-12-07-x86-gate-faz{0,1}-faz4.json)
- Karar: D-056 (Faz 4 kapısı Linux'ta geçti)
- Açık: v0.1.0 yayını, yayın anahtarı, ertelenen macOS/Windows paketleri, Faz 2–3 kapıları bu fazda koşulmadı
