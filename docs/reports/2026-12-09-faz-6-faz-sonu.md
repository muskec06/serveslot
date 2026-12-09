# Serveslot ilerleme raporu — 2026-12-09 — faz-6 faz sonu

## Özet
Faz 6 (Linux masaüstü) kapısı 6/6 geçti (D-074). Ara rapordan bu yana: Tk masaüstü demosu, paylaşımlı bellek/soket kıyası, olay güdümlü boşta döngü (serveslotd ve gömülü host), kapı betiği. İlk 2 saatlik gömülü soak gerçek bir yarış buldu (install/remove bayat durum okuyordu) → düzeltildi, testi var; RSS ölçütü ısınmayı sızıntıdan ayıran churn testiyle değişti (D-073).

## Tamamlanan adımlar (bu rapor dönemi)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| 04a-masaustu-uygulama | 9765ed7 | Tk penceresi, C → Python → Rust zinciri; eklenti çökünce pencere ayakta |
| 04b-masaustu-kiyas | f338a08 | Aynı zincir socketpair ile; 30–60 kare/sn'de eşit, hız iddiası yok (D-070) |
| 05-bosta-maliyet | e8d90c6 | serveslotd ve gömülü host olayla uyanır, boşta 1 uyanma/sn (D-071, D-072) |
| 06-faz6-kapisi | be1071b | gate_faz6.py; yarış düzeltmesi; churn sızıntı testi |

## Ölçümler
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Test sayısı / durum | 124 geçti, `check.sh` yeşil; linux/macos/windows CI yeşil | 118 | yeşil |
| serveslotd boşta (10 eklenti) | 1,0 uyanma/sn, CPU %0,017–0,033, RSS 3,8 MB x86 / 3,2 MB arm64 | 19,9 uyanma/sn | ≤2/sn, ≤5 MB |
| Gömülü host boşta | 1,0 uyanma/sn, CPU %0,02–0,05 | 193,6 uyanma/sn | ≤2/sn |
| Gömülü 2 sa soak | 478 öldürme, 120 paket döngüsü, hata 0; RSS 4588 → 4800 KB x86, 3936 → 4084 KB arm64 | ölçülmedi | 13/13 ölçüt |
| Gömülü churn (10 dk, 20 ms'de bir paket) | 11266 / 11867 döngü; ikinci → son çeyrek RSS +16 / +8 KB | — | ≤0,05 KB/döngü |
| Masaüstü demo (3 çökme, 30 sn) | kayıp 13–14 kare, geri dönüş 0,17–0,20 sn | 13 kare | pencere ayakta |
| Root'suz saldırgan eklenti | 61/61 iki mimaride | 60/60 (root) | hepsi reddedilir |
| serveslotd 2 sa soak (Faz 5 ölçütü) | RSS 5012 → 5036 KB x86, 4412 → 4468 KB arm64 | 4946 → 5004 KB | büyümez |
| Büyük kayıt (1 MB) aktarım | bu dönemde ölçülmedi | — | — |

Makineler: GitHub koşucuları, x86 EPYC 7763/9V45, arm64 ubuntu-24.04-arm. Kaynak: results/2026-12-09-gate-faz6.json, results/2026-12-09-*-kapi6-*.json (run 48291343519; fuzz 48254053038 ve rc.3 taslağı 48254056454 abe3471'den, çekirdek kodu aynı).

## Yeni kararlar
- D-069 Python + Tk demo · D-070 masaüstünde hız iddiası yok · D-071 boşta döngü ve bütçeler · D-072 gömülü host pidfd uyandırıcı · D-073 gömülü RSS ölçütü + churn · D-074 Faz 6 kapısı geçti

## Riskler ve açık konular
- Aşırı yükte kayıplı halka önceki aşamanın işini boşa harcatır (soket 405/sn, bellek 318–331/sn) → lossless konu örneği denenebilir.
- macOS/Windows gömülü kip hâlâ 5 ms yoklama; gerçek askıya alma (BOOTTIME) donanımda sınanmadı.
- serveslotd RSS x86'da 5,0 MB sınırında (soak altında) → izlenmeli.
- v0.1.0 yayını, SERVESLOT_RELEASE_KEY, paket deposu → kullanıcı kararı.

## Sıradaki
- Kullanıcı kararı: devam / yön değiştir / dur. Öneri: v0.1.0 yayını veya Faz 7 (geri basınçlı masaüstü akışları + macOS/Windows gömülü kip uyandırıcısı).
- Kullanıcıdan beklenen: sonraki faz kararı; yayın anahtarı ve yayın onayı.
