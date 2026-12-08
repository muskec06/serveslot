# Serveslot ilerleme raporu — 2026-12-08 — faz-5 faz sonu

## Özet
Faz 5 (Linux üretim sağlamlığı) kapısı 6/6 geçti (D-063). Kanıtın hepsi aynı commit (3e1b44a) üzerinde, iki mimaride CI'da üretildi: paket yükseltmesi/geri sürüm, 2 saatlik dayanıklılık, fuzz, saldırgan eklenti takımı ve Faz 4 kapısı (`v0.1.0-rc.2` taslağı). Ara rapordan bu yana: saldırgan eklenti takımı eklendi, eklenti süreç sayısı sınırsızdı (fork bombası) → varsayılan 512 ile sınırlandı.

## Tamamlanan adımlar (bu rapor dönemi)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| 05-guvenlik-gozden-gecirme | a39285b | 60 saldırı denemesi (dosya, /proc, ptrace, ağ, çekirdek arayüzleri, fork bombası, bellek); SECURITY.md |
| 06-faz5-kapisi | 3e1b44a | scripts/gate_faz5.py: 6 ölçüt, CI kanıtı + yerel status testleri |

## Ölçümler
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Test sayısı / durum | 118 geçti, `check.sh` yeşil; linux/macos/windows CI yeşil | 117 | yeşil |
| Yükseltme / geri sürüm | 28/28 iki mimaride (deb + rpm, systemd konteyneri) | 28/28 | geçer |
| serveslotd RSS, 2 saat yük (ilk → son üçte bir) | 4946 → 5004 KB x86 (Xeon 6975P-C), 4394 → 4436 KB arm64 | 4298 → 4340 KB (EPYC 7763) | ≤5 MB, büyümez |
| Dayanıklılık olayları | 479 öldürme, 80 kurulum, 39 kaldırma, kayıp 0; fd 96, thread 36 sabit | aynı | 10/10 ölçüt |
| Fuzz (hedef başına 30 dk) | 0 bulgu; manifest 16,4 M, package 22,8 M, signature 2,6 M, message 518,7 M deneme (EPYC 9V74) | 0 bulgu | 0 |
| Saldırgan eklenti | 60/60 iki mimaride; fork bombası 508 süreçte durdu | ölçülmedi | hepsi reddedilir |
| Faz 4 kapısı (bu commit'in paketleri) | 10/10 iki mimaride, imzasız taslak | 10/10 (rc.1) | geçer |
| Büyük kayıt (1 MB) aktarım | bu dönemde ölçülmedi | — | — |

Kaynak: results/2026-12-08-gate-faz5.json ve results/2026-12-08-*-kapi5-*.json (run 48036845407, 48036850682, 48036854552).

## Yeni kararlar
- D-062: eklenti süreç sınırı (varsayılan 512), saldırgan eklenti takımı her CI koşusunda.
- D-063: Faz 5 kapısı geçti; kanıt tek commit'te CI'dan.

## Riskler ve açık konular
- x86 RSS 5,0 MB ile hedef sınırında (önceki koşuda 4,3 MB; makine farklı, durum soketi eklendi) → Faz 6'da boşta bellek bütçesi ayrıca ölçülmeli.
- cgroup `pids.max` yolu hiçbir yerde sınanmadı (yerel ve CI'da cgroup devredilemiyor; RLIMIT yedeği sınandı) → gerçek systemd sunucuda ölçülmeli.
- GitHub özel açık bildirimi depoda kapalı → kullanıcı ayarı (Settings → Code security).
- v0.1.0 yayını, yayın anahtarı (SERVESLOT_RELEASE_KEY) → kullanıcı kararı.

## Sıradaki
- Kullanıcı kararı: devam / yön değiştir / dur. Öneri: v0.1.0 yayını (anahtar + taslağı yayınlama) veya Faz 6 (Linux masaüstü / gömülü kip derinleştirme).
- Kullanıcıdan beklenen: sonraki faz kararı; yayın anahtarı ve yayın onayı.
