# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-5/02 Dayanıklılık koşusu.
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-07 faz-4 faz sonu](reports/2026-12-07-faz-4-faz-sonu.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı (Linux; macOS/Windows paketleri ertelendi) | 10 | tamam |
| 5 | Linux üretim sağlamlığı | 6 | aktif |

## Faz 5

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-yukseltme-yolu](steps/faz-5/01-yukseltme-yolu.md) | tamam | (0e0cf81) |
| [02-dayaniklilik](steps/faz-5/02-dayaniklilik.md) | bekliyor | |
| [03-gozlemlenebilirlik](steps/faz-5/03-gozlemlenebilirlik.md) | bekliyor | |
| [04-fuzz](steps/faz-5/04-fuzz.md) | bekliyor | |
| [05-guvenlik-gozden-gecirme](steps/faz-5/05-guvenlik-gozden-gecirme.md) | bekliyor | |
| [06-faz5-kapisi](steps/faz-5/06-faz5-kapisi.md) | bekliyor | |
## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-5/01-yukseltme-yolu — tamam (0e0cf81, düzeltme 0e549f3)
- Ne var: deb postinst ve rpm %postun yükseltme/geri sürümde `systemctl try-restart`; package_linux.sh `--test-version V` (HEAD'i V olarak paketler, yayınlanmaz); scripts/upgrade_check.py (systemd'li ubuntu:24.04/fedora:42 konteyneri, eski→yeni→eski); linux.yml `upgrade` işi
- Sonraki adımın kullanacağı: upgrade_check.py içindeki systemd konteyneri kalıbı (IMAGES, ex()), örnekleyici
- Çalıştır: `bash scripts/package_linux.sh --out old && bash scripts/package_linux.sh --test-version 0.1.1 --out new && sudo python3 scripts/upgrade_check.py --old old --new new`
- Ölçüm: 28/28 iki mimaride; eklenti kesintisi deb 60–63 ms, rpm 116–186 ms (EPYC 9V74 ve arm64 koşucu, run 47907077430; results/2026-12-07-{x86,arm64}-yukseltme.json)
- Karar: D-058 (paket yükseltmesi çalışan servisi yeniden başlatır)
- Açık: yerelde fedora imajı proxy sertifikası yüzünden kurulamıyor (rpm yalnız CI'da)

### faz-4/08b-faz4-kapanis — tamam (56b669e)
- Ne var: Faz 0 (6/6) ve Faz 1 (9/9) kapıları bu sürümle yeniden geçti; faz sonu raporu
- Sonraki adımın kullanacağı: Faz 5 tanımlı değil; kullanıcı kararı
- Çalıştır: `sudo python3 scripts/gate_faz0.py`, `sudo python3 scripts/gate_faz1.py`
- Ölçüm: Xeon @2.30GHz 4 çekirdek VM (results/2026-12-07-x86-gate-faz{0,1}-faz4.json)
- Karar: D-056 (Faz 4 kapısı Linux'ta geçti)
- Açık: v0.1.0 yayını, yayın anahtarı, ertelenen macOS/Windows paketleri, Faz 2–3 kapıları bu fazda koşulmadı

### faz-4/08a-faz4-kapisi — tamam (70e5113, düzeltmeler 5d14cd0, 2c5dc4f)
- Ne var: scripts/gate_faz4.py (9 ölçüt, 10 satır: özet/imza, kurulum, C+Python+Rust zinciri, systemd, çökme izolasyonu, imzalı kurulum+geri alma+ret, purge, lisans, belgeler); release.yml `gate` işi (systemd'li koşucu, `gate_only`)
- Sonraki adımın kullanacağı: Actions "release" tag=v0.1.0-rc.1 gate_only=true
- Çalıştır: `python3 scripts/gate_faz4.py --pkg <taslak dosyaları> --stage target/release/serveslot-stage` (sudo'lu, systemd'li temiz makine)
- Ölçüm: 10/10 x86_64 (Xeon 6975P-C, Ubuntu 24.04) ve 10/10 aarch64 (Ubuntu 24.04, Azure) (run 47879204418; results/2026-12-07-{x86,arm64}-gate-faz4.json)
- Bulgu: ilk iki koşuda kapı hataları: ilk kurulum update.json yazmaz; belge sınaması iki mimarinin dosyalarıyla koşmuştu; nobody'nin /proc/<pid>/exe'si okunmaz
- Açık: taslak imzasız (anahtar kullanıcıda); Faz 0–1 kapıları ve faz raporu 08b'de

