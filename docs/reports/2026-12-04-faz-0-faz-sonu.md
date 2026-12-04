# Hostslot ilerleme raporu — 2026-12-04 — faz-0 faz sonu

## Özet
Faz 0 kapısı geçti (6/6, results/2026-12-04-x86-gate-faz0.json). Edgeslot halkası ≥64 KB kayıtta std IPC'den
1.8–7, gRPC'den 3.7–21 kat hızlı ve GB başına 2–6 kat az CPU harcıyor. Sunucu (systemd, 100 eklenti, 1 saat) ve
gömülü kip çalışıyor. Karar: devam (D-013). Zayıf yanlar: çekirdek büyük veri için eksik, WASM'a hesap üstünlüğü dar.

## Tamamlanan adımlar (ara rapordan beri)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| 03c-kiyas-docker | abfe1ad | İlk kayda 5.7 vs 297 ms, toplam RSS 5.6 vs 190 MB |
| 04a-sunucu-systemd | 6541c17 | Type=notify, watchdog, journald (eklenti adıyla), unit, SERVER.md |
| 04b-sunucu-yuk | 24d4dd3 | 100 eklenti, 1 saat: sızıntı yok, 329 çöküşte diğerleri etkilenmedi |
| 05-gomulu-kip | f1b749d | hostslot crate + C ABI; çöküşte ~22 ms'de dönüş, %1 çerçeve kaybı |
| 06-faz0-kapisi | (bu commit) | gate_faz0.py: 6/6 geçti |

## Ölçümler (Xeon 2.3 GHz 4 vCPU VM, cgroup v1; kapı koşusu)
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Test sayısı / durum | 12 / yeşil | 5 | yeşil |
| hostslotd boşta / 100 eklentide RSS | 3.9 MB (100 eklenti) | ölçülmedi | ≤5 MB |
| Eklenti başına ek bellek | ~0.16 MB PSS (1.25 MB RSS) | ölçülmedi | |
| 1 MB: halka vs unix-stream / gRPC akışı | 2.3 / 5.5 kat hızlı; CPU 0.16 vs 0.34 / 1.03 s/GB | 2.1 / 4.8 kat | üstün |
| Hesap: native AVX vs wasmtime | 1.1–1.8 kat hızlı (x86-64 temel native 0.8–0.9 kat) | aynı | native ≥ WASM |
| Docker'a karşı açılış / bellek | 52 / 34 kat az | — | |
| Gömülü kip çöküş sonrası dönüş | ~22 ms (backoff 20 ms) | — | uygulama ayakta |

## Yeni kararlar
- D-011 journald aktarımı · D-012 gömülü kip tasarımı · D-013 kapı: devam, Faz 1 sırası

## Riskler ve açık konular
- Çekirdek: kayıt ≤64 KB, kopyasız okuma API'si yok, halka kayıplı; ölçülen 4 MB üstünlüğü ürün API'siyle değil.
  → Faz 1'in ilk adımları Edgeslot'ta (D-003).
- WASM'a karşı hesap farkı yalnız AVX ile; temel derlemede native geride. Konum: veri geçişi + her dil/ikili.
- Ölçümler VM ve cgroup v1'de; cgroup v2 ve çıplak makine ölçülmedi → Faz 1/08. Ad çakışması (D-009) → Faz 1/01.

## Sıradaki
- Faz 1: 01 yeni ad, 02–04 Edgeslot çekirdek (büyük kayıt, kopyasız okuma + akış kontrolü, günlük kancası),
  05 SDK, 06 paket/geri alma, 07 gerçek iş yükü, 08 cgroup v2 ölçümü, 09 belgeler, 10 kapı.
- Kullanıcıdan beklenen: yok (kararlar devredildi); ad seçiminden önce marka hukuku araştırması önerilir.
