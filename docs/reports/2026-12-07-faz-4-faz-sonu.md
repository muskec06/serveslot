# Serveslot ilerleme raporu — 2026-12-07 — faz-4 faz sonu

## Özet
Faz 4 (yayın hazırlığı) Linux için tamam. Kullanıcı kararıyla macOS ve Windows paketleri ertelendi (D-055). Serveslot 0.1.0 iki mimaride paket olarak kurulabiliyor: x86_64 ve aarch64 için deb, rpm ve tar.gz. Yayın hattı paketleri iki kez derleyip birebir aynı çıktıyı doğruluyor ve yalnız taslak Release oluşturuyor. Faz 4 kapısı iki mimaride 10/10 geçti. Faz 0 ve Faz 1 kapıları bu sürümle hâlâ geçiyor.

## Tamamlanan adımlar (ara rapordan beri)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| 06-yayin-hatti | 54cd680 | release.yml: tekrar üretilebilir paketler, 10 kurulum sınaması, taslak Release |
| 07-kurulum-belgeleri | c2952eb | docs/INSTALL.md CI'da yazıldığı gibi koşar; README Linux hızlı başlangıç |
| 08a-faz4-kapisi | 2c5dc4f | gate_faz4.py: taslaktan kurulan ürün, systemd'li koşucuda |
| 08b-faz4-kapanis | bu commit | Faz 0–1 kapıları yeniden; bu rapor |

## Ölçümler
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Faz 4 kapısı x86_64 (Xeon 6975P-C, Ubuntu 24.04) | 10/10 | — | hepsi |
| Faz 4 kapısı aarch64 (Ubuntu 24.04, Azure) | 10/10 | — | hepsi |
| Faz 0 kapısı (Xeon @2.30GHz, 4 çekirdek VM) | 6/6 | 6/6 (12-04) | hepsi |
| Faz 1 kapısı (aynı makine) | 9/9 | 9/9 (12-07) | hepsi |
| Tekrar üretilebilirlik (2 derleme) | iki mimaride aynı özetler | ölçülmedi | aynı |
| Paket boyutu deb x86_64 / aarch64 | 0,81 / 0,68 MB | — | ölçülür |
| Test sayısı / durum | 109 geçti, check.sh yeşil | 109 | yeşil |

Kaynak: results/2026-12-07-{x86,arm64}-gate-faz4.json, results/2026-12-07-x86-gate-faz{0,1}-faz4.json, results/2026-12-07-yayin-hatti.json.

## Yeni kararlar
- D-055: macOS/Windows paketleri ertelendi; yayın hattı, belgeler ve kapı yalnız Linux; taslak Release; etiketsiz elle koşu; tekrar üretilebilirlik zorunlu.

## Riskler ve açık konular
- Taslak imzasız: SERVESLOT_RELEASE_KEY tanımlı değil → anahtar sahipliği kullanıcıda (packaging/release-keys/README.md).
- macOS/Windows paketleri (04–05) ertelendi; ücretli imza (Developer ID, Authenticode) kullanıcı kararı.
- Ubuntu 22.04 / RHEL 9 (glibc < 2.36) desteklenmiyor.
- İki sürüm arası yükseltme yolu sınanmadı (henüz tek sürüm var).
- Faz 2–3 kapıları (macOS, Windows) bu fazda yeniden koşulmadı; kod değişikliği Linux paketleme ve CLI ile sınırlı.

## Sıradaki
- Kullanıcıdan beklenen: v0.1.0'ı yayınlamak (taslağı yayınla + etiket); yayın anahtarı; Faz 5'in yönü (devam / yön değiştir / dur).
