# Serveslot ilerleme raporu — 2026-12-05 — faz-1 ara (ara kapı)

Ham veri: `python3 scripts/progress.py`, results/2026-12-05-x86-gate-faz1.json.

## Özet
Faz 1 ara kapısı: çekirdek gerektirmeyen 6 ölçütün 6'sı geçti; 2 ölçüt Edgeslot çekirdek isteklerini
bekliyor (E-1 büyük kayıt, E-2 kopyasız okuma). Karar (D-019): Faz 2'ye geçilmez; 10b son kapı, E-1/E-2/E-3/E-5
ve ertelenen 02–04, 06b, 07b bitince. Bu dönemde cgroup v2 ilk kez sınandı (VM, 14/14) ve belgeler yazıldı.

## Tamamlanan adımlar (bu rapor dönemi)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| faz-1/08-cgroup-v2-olcum | c4cec94 | Debian 13 VM'de memory.max/cpu.max, OOM'da yalnız eklenti; 14/14 |
| faz-1/09-belgeler | 7061632 | PLUGINS, EMBEDDING, BENCHMARKS; doc_check temiz klonda 3/3 |
| faz-1/10a-faz1-ara-kapi | (bu commit) | gate_faz1.py: 6 PASS, 2 PENDING |

## Ölçümler (Xeon 2.3 GHz, 4 vCPU VM; kapı dosyası)
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Test sayısı / durum | 16 / yeşil | 16 | yeşil |
| Faz 0 ölçütleri (yeniden) | 6/6 | 6/6 | tümü |
| Medya hattı CPU ms/çerçeve: halka / soket / gRPC akış / unary | 14.5 / 16.0 / 23.4 / 27.3 | 13.7 / 16.3 / 24.7 / 26.6 | halka en az |
| 30 fps p50: halka / soket / gRPC akış | 13.1 / 14.0 / 18.0 ms | 13.8 / 14.3 / 18.7 | halka en düşük |
| cgroup v2 denetimi (VM, TCG) | 14/14 | ölçülmedi | tümü |
| Belge komutları (temiz klon) | 3/3 | yok | tümü |

## Yeni kararlar
- D-018: cgroup v2 denetimi qemu + Debian 13 ile (yalnız işlevsel).
- D-019: Faz 1 kapısı 10a/10b; ara kapı "pending"; Faz 2 başlamaz.

## Riskler ve açık konular
- Medya hattında halka–soket farkı dar (%10 CPU, ~1 ms): iş işlem ağırlıklı; ölçüt kırılgan olabilir.
- Ertelenen 5 adım Edgeslot'a bağlı; Edgeslot'ta başka oturum etkin (Faz 4) → eşgüdüm kullanıcıda.
- macOS (Faz 2) için deneme makinesi yok → Mac (Remote Control) veya ücretli CI kararı kullanıcıda.

## Sıradaki
- Edgeslot E-1, E-2 (sonra E-3, E-5) → faz-1/02, 03, 04, 06b, 07b → 10b.
- Kullanıcıdan beklenen: Edgeslot çekirdek isteklerinin sırası; GitHub repo adı; Faz 2 deneme makinesi.
