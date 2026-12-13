# Serveslot ilerleme raporu — 2026-12-13 — faz-9 faz sonu

## Özet
Faz 9 kapısı 5 ölçütün 4'ünü geçti; kanıtın tamamı tek commit'ten (19c549b), Faz 8–4 kapıları aynı kanıtla geçiyor. Ödünç (kopyasız) API Rust, C, Python ve gömülü hostta (Rust + C ABI) var; testleri üç platformda yeşil, saldırı takımı ödünç alan kurbanlarla da yeşil.
Kaçan tek hücre: EPYC 7763'te 4 MB C ödünç yolu CPU'su kopyalı yolun 0,605'i (hedef ≤0,6, verim 1,62×). Hedef esnetilmedi; istisna kararı sizde (D-111).

## Tamamlanan adımlar (bu rapor dönemi)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| 07 Faz 9 kapısı | 19c549b | gate_faz9.py; kapı sırasında bulunan iki sorun düzeltildi (aşağıda) |

## Ölçümler
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Test sayısı / durum | check.sh 164 geçti; linux/macos/windows/audit/fuzz/sanitize/release CI yeşil | 154 (Faz 8 sonu) | yeşil |
| Rust ödünç / kopya, 1 MB | 2,47× EPYC 7763, 1,71× arm64 (ödünç/yerinde 0,99 / 1,06) | 1,6–1,9× | ≥1,5× |
| C ödünç / kopya, 1 MB (verim, CPU) | 2,07× / 0,47 EPYC 7763; 1,75× / 0,53 arm64; 4 MB x86 CPU 0,605 | — | ≥1,5× / ≤0,6 |
| Ödünç / Unix soket, 1 MB | Rust 6,39× / 4,41×, C 5,27× / 3,28× (EPYC 7763 / arm64); C 4 MB x86 2,71× | Rust 3,8–7,5× (01) | ≥3× |
| Python ödünç / Python soket, CRC-32 | 1,39–1,51× (CPU 0,60–0,61) | — | ≥3× (açık, D-109) |
| Saldırı takımı | 10/10 saldırı × 5 kurban, x86 + arm64; macOS, Windows 10/10 | 3 kurban | hepsi |
| 2 saatlik soak, RSS | 5156→5172 KB x86, 4468→4490 KB arm64 | 5100→5128 / 4508→4538 | sızıntı yok |
| Fuzz, sanitizer, RUSTSEC, unsafe | 5×30 dk bulgu yok; ASan/TSan temiz; 283 crate temiz; 287 unsafe, gerekçesiz 0 | aynı | temiz |

Makineler: GitHub koşucuları (zero-copy x86 EPYC 7763, arm64; masaüstü x86 Xeon 6975P-C). Kaynak: results/2026-12-13-gate-faz9.json, results/2026-12-13-kapi9-*.json, -buyuk-kiyas.json, -kopyasiz-zincir.json.

## Yeni kararlar
- D-109: Python ≥3× hedefi CRC-32 yüküyle ölçülür; gerekçeli açık.
- D-110: ödünç/yerinde ölçütü `rust-loan` ile `rust-loan-call`ın iyisiyle; embedded soak'ta yarışan öldürme bir kez yenilenir.
- D-111: Faz 9 kapısı 4/5; EPYC 7763 4 MB C CPU istisnası kullanıcıda.

## Riskler ve açık konular
- Kapıda bulunanlar: (1) demo aktarıcı kayıplı girişi yerinde okurken yavaş derlemede kareleri yırtık atıyordu → `recv_with` (kayıplıda denetimli kopya); (2) demo soak'ta aktarıcının kendi çöküşü öldürmeyle faz kilitliyordu → yeniden deneme; TSan demo testi 250 kare/sn.
- C 4 MB EPYC 7763'te sınırda (CPU 0,55–0,605, soket 2,71–3,09×); Python CRC yükünde 1,5× (darboğaz iş).
- Kayıpsız zincirde aşırı yük gecikmesi yüksek (p50 21–24 ms, soket 5 ms).

## Sıradaki
- Faz 10 seçimi. Öneri: v0.1.0 yayın hazırlığı (CHANGELOG, imzalı paketler; yayın anahtarı ve yayın onayı sizde). Alternatifler: C 4 MB / kayıpsız gecikme iyileştirmesi; macOS/Windows paketleri; benimseme örnekleri (gerçek iş yükü entegrasyonları).
- Kullanıcıdan beklenen: devam / yön değiştir / dur ve C 4 MB istisnasına onay.
