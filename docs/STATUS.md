# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-4/03a Linux paketleri: tar.gz ve deb.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-07 faz-3 faz sonu](reports/2026-12-07-faz-3-faz-sonu.md)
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
| [03a-linux-paketleri-deb](steps/faz-4/03a-linux-paketleri-deb.md) | yarım | |
| [03b-linux-paketleri-rpm-arm](steps/faz-4/03b-linux-paketleri-rpm-arm.md) | bekliyor | |
| [04-macos-paketi](steps/faz-4/04-macos-paketi.md) | bekliyor | |
| [05-windows-paketi](steps/faz-4/05-windows-paketi.md) | bekliyor | |
| [06-yayin-hatti](steps/faz-4/06-yayin-hatti.md) | bekliyor | |
| [07-kurulum-belgeleri](steps/faz-4/07-kurulum-belgeleri.md) | bekliyor | |
| [08-faz4-kapisi](steps/faz-4/08-faz4-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-4/02-bagimlilik-lisans-denetimi — tamam (184c1d0)
- Ne var: scripts/license_audit.py (`cargo metadata` kapanışı, SPDX ifade denetimi, OSV querybatch, `--offline`); THIRD_PARTY_NOTICES.md; linux.yml `audit` işi
- Sonraki adımın kullanacağı: paketlere THIRD_PARTY_NOTICES.md + LICENSE girer
- Çalıştır: `python3 scripts/license_audit.py`
- Ölçüm: 28 dış crate, izinsiz lisans 0, bilinen açık 0 (OSV, 2026-12-07; results/2026-12-07-lisans-denetimi.json)
- Karar: D-052
- Açık: ticari lisans metni ve CLA kullanıcıda (D-047)

### faz-4/01-surum-politikasi — tamam (20571ed)
- Ne var: Cargo.toml sürüm 0.1.0, rust-version 1.85; CHANGELOG.md; docs/VERSIONING.md (semver, protokol/C ABI/manifest/paket kuralları); C `SSP_VERSION`, Python `__version__`; crates/serveslot-sdk/tests/version.rs; .github/workflows/linux.yml (MSRV derleme)
- Sonraki adımın kullanacağı: `serveslot_sdk::version()`; ürün crate'leri = proto, sdk, core, serveslotd, serveslot, stage (bench hariç)
- Çalıştır: `cargo +1.85 build -p serveslotd` · Actions "linux"
- Ölçüm: MSRV 1.85 (1.84 bağımlılık manifestini okuyamaz; 1.85 Linux, Windows, macOS hedeflerinde check yeşil, bu VM)
- Karar: D-051
- Açık: aarch64 Linux sınanmadı (CHANGELOG'da yazıyor; 03'te CI'a girecek)

### faz-3/08a-windows-64k — tamam (c6ca2e9)
- Ne var: proto windows.rs `wait` engellemeden önce 1000 yoklama (`SERVESLOT_WAIT_SPIN`), son beklemesi zaman aşan iş parçacığı yoklamaz; `wait_stats()` sayaçları; bench `wait-stats` iletimi; windows.yml girdileri `exp`, `gate`, `quick`
- Sonraki adımın kullanacağı: Faz 3 kapandı; sonraki faz tanımlı değil (PROJECT.md 0–3)
- Çalıştır: Actions "windows" gate=true
- Ölçüm: EPYC 9V74 64 KiB en iyi halka 4,3–6,8 → 17,7–38,1 GB/s, AF_UNIX 6,3–11,5 (16/16 tur, run 47814959386); kapı 9/9 EPYC 9V45 (run 47808864554); boşta 1,1 M çevrim/s (results/2026-12-07-x86-win-{64k-spin,64k-spin-default,uyandirma-spin}.json, x86-gate-faz3-c.json)
- Karar: D-048 (yoklama), D-049 (kapı geçti)
- Açık: 9V74'te tam kapı koşusu yapılmadı (yalnız 64 KiB ölçütü 8 işlik deneyle); Docker/Linux konteyneri ölçülemedi; dağıtım K=2 düşüşü

