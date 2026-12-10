# Serveslot ilerleme raporu — 2026-12-10 — faz-7 faz sonu

## Özet
Faz 7 kapısı geçti (3/3). Masaüstü zinciri kayıpsız (lossless) kipte aşırı yükte 0 kare kaybediyor; kare başına en az CPU'yu bu yol harcıyor. macOS ve Windows gömülü host'ları artık olayla uyanıyor. Faz 6 kapısı aynı kanıtla hâlâ geçiyor. Açık nokta: EPYC 7763'te lossless verim sokete göre 3 ölçümün 2'sinde 0,95× hedefinin altında kaldı.

## Tamamlanan adımlar (bu rapor dönemi)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| 03-windows-gomulu-uyandirici | e09a586 | WaitForMultipleObjects uyandırıcısı; boşta dilim 2→100 ms; slots taraması 5 sn |
| 04-faz7-kapisi | 8d68d79, a01d7d5 | gate_faz7.py; masaüstü kıyasında yolda kalan kare artık kayıp sayılmıyor |

## Ölçümler
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Test sayısı / durum | 130 geçti, `check.sh` yeşil; linux/macos/windows/fuzz CI yeşil | 130 | yeşil |
| Lossless / soket verimi, aşırı yük | 1,03× x86 (Xeon 6975P), 1,68× arm64 | 0,86–1,06× | ≥0,95×, kayıp 0 |
| Lossless kayıp / kare başı CPU | 0 kare; 3,57 ms x86, 2,39 ms arm64 (soket 4,40 / 4,29) | 3,0–4,2 ms | kayıp 0 |
| Gömülü host boşta, macOS arm64 | 1,13 uyanma/sn, CPU %0,029 | 5 ms yoklama | ≤2/sn |
| Gömülü host boşta, Windows x86 | CPU %0,026, 0,78 Mdöngü/sn | 5 ms yoklama | ≤%0,1 |
| Gömülü 2 sa soak | 478 öldürme, 120 paket döngüsü; RSS 4696→4808 KB x86, 3972→4156 KB arm64 | 4588→4800 KB | 13/13 |
| Fuzz (4 hedef × 30 dk) | bulgu yok | bulgu yok | bulgu yok |
| Büyük kayıt (1 MB) aktarım | bu dönemde ölçülmedi | — | — |

Makineler: GitHub koşucuları (x86 Xeon 6975P-C / EPYC 7763, arm64 ubuntu-24.04-arm, macos-15 M1 sanal, Windows Server 2025 AMD). Kaynak: results/2026-12-10-gate-faz7.json, results/2026-12-10-*-kapi7-*.json (run 48457793566, 48475903395, fuzz 48457796365, rc.4 taslağı 48475441759).

## Yeni kararlar
- D-080: Güvenlik denetimi fazı plana eklendi.
- D-081: Windows uyandırıcısı, boşta dilim katlanması, slots taraması 5 sn, Windows CPU bütçesi.
- D-082: Faz 7 kapısı geçti; EPYC 7763'teki verim açığı açık konu olarak kaldı.

## Riskler ve açık konular
- EPYC 7763'te lossless verim soketin 0,86/0,88/0,97 katı. Öteki makinelerde 1,03–1,68×. → C/Python SDK'ya kopyasız okuma/yazma (slot içinde işleme) önerilir; ürün iddiası "kayıpsız ve CPU verimli" ile sınırlı.
- Lossless gecikme aşırı yükte yüksek: medyan 31 ms x86, soket 5 ms. → Belgelendi; gerçek zamanlı akış için kayıplı kip.
- Windows'ta boşta eklenti ~10 uyanma/sn (D-071'in 0,5/sn'si tutmuyor; CPU bütçesi tutuyor).
- Güvenlik: saldırgan takımı yalnız Linux'ta; paylaşımlı bellek protokolü saldırıları test edilmedi (D-080).

## Sıradaki
- Önerilen Faz 8: güvenlik denetimi (docs/plans/faz-8-guvenlik-taslak.md). Alternatif: kopyasız SDK API'si + 7763 verimi.
- Kullanıcıdan beklenen: devam / yön değiştir / dur kararı; v0.1.0 yayını hâlâ kullanıcı kararı.
