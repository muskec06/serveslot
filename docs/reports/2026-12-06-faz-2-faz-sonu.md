# Serveslot ilerleme raporu — 2026-12-06 — Faz 2 faz sonu

## Özet
Faz 2 kapısı macOS'ta (Apple Silicon) 9/9 geçti; Linux'ta Faz 1 kapısı hâlâ 9/9. Serveslot macOS'ta ürün olarak
tamam: Seatbelt sanal alanı, bellek sınırı, çökme izolasyonu, C/Python/Rust SDK, launchd servisi, imzalı paket ve
kendini güncelleme. En önemli bulgu: macOS'ta Unix soketin varsayılan tamponu 8 KiB; adil kıyas için soketler 4 MiB
tamponla da ölçüldü (D-031). Bu ayarla tek alıcıda halkanın üstünlüğü Linux'takinden küçük, dağıtımda büyük.

## Tamamlanan adımlar (bu rapor dönemi)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| 06b paket/güncelleme | 5574adc | launchd altında imzalı paket, geri alma, çalışma zamanı güncellemesi (16/16) |
| 07a IPC kıyası | add2e42 | serveslot-bench macOS'ta; soketler varsayılan ve 4 MiB tamponla |
| 07b hat/Wasm/Docker | 2d9faad | medya hattı, native vs wasmtime; Docker ölçülemedi (VM içinde hipervizör yok) |
| 08 kapı | (bu commit) | scripts/gate_faz2.py macOS'ta 9/9; Faz 3 adımları |

## Ölçümler (macOS: Apple M1 (Virtual) 3 vCPU, GitHub Actions; Linux: Xeon 4 vCPU VM)
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Kapılar | macOS gate_faz2 9/9; Linux gate_faz1 9/9 | Faz 1 9/9 | geçer |
| 64 KiB–4 MiB: kayıpsız konu vs Unix soket (4 MiB tampon), kapı koşusu | 1.9–3.6× MB/s, 2.5–3.7× az CPU/GB | Linux 1.8–6.9× | soketten iyi |
| aynı, 07a koşusu (çekirdek halka, tek alıcı) | 64 KiB 1.5×, 4 MiB eşit, 4 KiB soket önde | — | — |
| Dağıtım K=4 (1 MB): halka vs soket (4 MiB) | 50.1 vs 8.5 GB/s (5.9×) | Linux 5.6× | — |
| Medya hattı, serveslotd vs soket | CPU 15.7 vs 19.2 ms/kare, p50 28.9 vs 31.4 ms | Linux −18 % CPU | soketten iyi |
| Native vs wasmtime | 1.4–1.6× hızlı (5 tur) | Linux 1.1–1.8× | native hızlı |
| Kendini güncelleme boşluğu | 64–179 ms (debug, CI VM) | 133 ms | ölçülür |
Kaynak: results/2026-12-06-arm64-gate-faz2.json, 2026-12-06-x86-gate-faz1.json, 2026-12-05/06-arm64-*.json

## Yeni kararlar
- D-031: macOS'ta soket/gRPC varsayılan ve 4 MiB tamponla ölçülür; kıyas yalnız aynı CI işi içinde.
- D-032: Faz 2 kapısı geçti (kullanıcı kararı bekleniyor: devam / yön değiştir / dur).

## Riskler ve açık konular
- CI VM'leri arasında mutlak sayılar ~3× oynuyor; çıplak Mac'te ölçülmedi → iddialar oranla yazılır.
- Tek alıcıda macOS avantajı küçük → konum: dağıtım, CPU ve kayıpsız yerinde okuma.
- Linux'ta sdks testi bir kez yük altında zaman aşımına uğradı (sonra 6/6 geçti) → izleniyor.

## Sıradaki
- Faz 3 (Windows): 01 CI ortamı ve kırılma listesi, 02a/02b handle geçişi ve süreç başlatma, 03 uyandırma.
- Kullanıcıdan beklenen: devam / yön değiştir / dur kararı; Faz 3 sonunda lisans/ürün kararı.
