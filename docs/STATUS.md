# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-4/08b Faz 4 kapanışı (eski kapılar, faz raporu, karar).
**Rapor sayacı:** 3/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-07 faz-4 ara](reports/2026-12-07-faz-4-ara.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı | 9 | aktif |

## Faz 4

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-surum-politikasi](steps/faz-4/01-surum-politikasi.md) | tamam | (20571ed) |
| [02-bagimlilik-lisans-denetimi](steps/faz-4/02-bagimlilik-lisans-denetimi.md) | tamam | (184c1d0) |
| [03a-linux-paketleri-deb](steps/faz-4/03a-linux-paketleri-deb.md) | tamam | (2ef675e) |
| [03b-linux-paketleri-rpm-arm](steps/faz-4/03b-linux-paketleri-rpm-arm.md) | tamam | (0f97ca7) |
| [04-macos-paketi](steps/faz-4/04-macos-paketi.md) | ertelendi (D-055) | |
| [05-windows-paketi](steps/faz-4/05-windows-paketi.md) | ertelendi (D-055) | |
| [06-yayin-hatti](steps/faz-4/06-yayin-hatti.md) | tamam | (54cd680) |
| [07-kurulum-belgeleri](steps/faz-4/07-kurulum-belgeleri.md) | tamam | (c2952eb) |
| [08a-faz4-kapisi](steps/faz-4/08a-faz4-kapisi.md) | tamam | (2c5dc4f) |
| [08b-faz4-kapanis](steps/faz-4/08b-faz4-kapanis.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-4/08a-faz4-kapisi — tamam (70e5113, düzeltmeler 5d14cd0, 2c5dc4f)
- Ne var: scripts/gate_faz4.py (9 ölçüt, 10 satır: özet/imza, kurulum, C+Python+Rust zinciri, systemd, çökme izolasyonu, imzalı kurulum+geri alma+ret, purge, lisans, belgeler); release.yml `gate` işi (systemd'li koşucu, `gate_only`)
- Sonraki adımın kullanacağı: Actions "release" tag=v0.1.0-rc.1 gate_only=true
- Çalıştır: `python3 scripts/gate_faz4.py --pkg <taslak dosyaları> --stage target/release/serveslot-stage` (sudo'lu, systemd'li temiz makine)
- Ölçüm: 10/10 x86_64 (Xeon 6975P-C, Ubuntu 24.04) ve 10/10 aarch64 (Ubuntu 24.04, Azure) (run 47879204418; results/2026-12-07-{x86,arm64}-gate-faz4.json)
- Bulgu: ilk iki koşuda kapı hataları: ilk kurulum update.json yazmaz; belge sınaması iki mimarinin dosyalarıyla koşmuştu; nobody'nin /proc/<pid>/exe'si okunmaz
- Açık: taslak imzasız (anahtar kullanıcıda); Faz 0–1 kapıları ve faz raporu 08b'de

### faz-4/07-kurulum-belgeleri — tamam (c2952eb, düzeltme e1fc27e)
- Ne var: docs/INSTALL.md (özet, kurulum, ilk eklenti, yükseltme, kaldırma); scripts/install_doc_check.sh (`<!-- install-check all|deb|rpm [expect=] -->` bloklarını root olarak koşar); README "Quick start (Linux)", başarım iddiaları BENCHMARKS'a bağlı; linux.yml ve release.yml'da sınama
- Sonraki adımın kullanacağı: `sh scripts/install_doc_check.sh deb|rpm <paket klasörü>`
- Çalıştır: temiz konteynerde root: `sh scripts/install_doc_check.sh deb dist`
- Ölçüm: 2 mimari × 5 imajda 7/7 blok yeşil (run 47860422186); doc_check.py 3/3 (yerel); results/2026-12-07-kurulum-belgesi.json
- Bulgu: ilk koşuda `SHA256SUMS-linux-*` .sig'i de yakaladı (10/10 kırmızı) → `$(uname -m)`
- Açık: systemctl blokları ve iki sürüm arası yükseltme sınanmadı (konteynerde systemd yok; tek sürüm var)

### faz-4/06-yayin-hatti — tamam (54cd680)
- Ne var: .github/workflows/release.yml (`v*` etiketi veya elle `tag` girdisi → 2 mimari × 2 derleme → `reproducible` → 10 kurulum sınaması → `draft`); package_linux.sh SOURCE_DATE_EPOCH ile tekrar üretilebilir; packaging/release-keys/README.md
- Sonraki adımın kullanacağı: taslak Release dosya adları `serveslot_<v>_<debarch>.deb`, `serveslot-<v>-1.<arch>.rpm`, `serveslot-<v>-linux-<arch>.tar.gz`, `SHA256SUMS-linux-<arch>[.sig]`
- Çalıştır: Actions "release", tag=v0.1.0-rc.1 (git etiketi oluşmaz)
- Ölçüm: x86_64 ve aarch64'te iki bağımsız derlemenin paket özetleri aynı; 10/10 kurulum yeşil; taslak v0.1.0-rc.1, 8 dosya (run 47854234979, results/2026-12-07-yayin-hatti.json)
- Karar: D-055 (macOS/Windows ertelendi; taslak, etiketsiz elle koşu, tekrar üretilebilirlik zorunlu)
- Açık: SERVESLOT_RELEASE_KEY tanımlı değil → taslak imzasız (anahtar kullanıcıda; packaging/release-keys/README.md)

