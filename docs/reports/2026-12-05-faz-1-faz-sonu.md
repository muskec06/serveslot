# Serveslot ilerleme raporu — 2026-12-05 — faz-1 faz sonu

## Özet
Faz 1 kapısı geçti (9/9, results/2026-12-05-x86-gate-faz1-10b.json). Linux sunucu/masaüstü ürünü tamam: büyük kayıt,
kayıpsız konu + yerinde okuma, C/Python SDK, imzalı paket ve geri alma, çalışma zamanının kendini güncellemesi,
journald kancası, cgroup v2. Çekirdek bu repoda (D-023); repo public, lisans AGPL-3.0-only (D-026). Karar: devam, Faz 2 macOS.

## Tamamlanan adımlar (son rapordan beri)
| Adım | Commit | Bir cümle |
| --- | --- | --- |
| bağımsızlık (D-023) | 9e74af1 | Çekirdek crate'leri repoya alındı, Edgeslot bağı yok |
| 04-gunluk-kancasi | 67de85b | `Config.line_sink`; journald'a satır anında, LogFollower yok |
| 06b-kendini-guncelleme | c71431a | `--runtime-root`: execve ile aynı pid, çöken sürüm geri alınır |
| 10b-faz1-kapisi | (bu commit) | Ölçüt 5'e serveslotd medya hattı, ölçüt 9 systemd; 9/9 |

## Ölçümler (Xeon 2.3 GHz 4 vCPU VM; kapı koşusu)
| Metrik | Değer | Önceki | Hedef |
| --- | --- | --- | --- |
| Test sayısı / durum | 101 / yeşil | 99 | yeşil |
| Medya hattı CPU ms/kare: halka / soket / gRPC akış | 17.6 / 19.8 / 31.2 | 13.7 / 16.3 / 24.7 (başka gün) | halka en az |
| Medya hattı serveslotd / soket: CPU ms/kare; 30 fps p50 | 16.3 / 19.0; 15.8 / 18.7 ms | 16.3 / 19.8 | soketten iyi |
| 4 MiB tam hız, her baytı tarayan alıcı: kayıpsız kopya / yerinde / soket | 1 315 / 983 / 1 155 MB/s, 0 kayıp | 1 327 / 940 / 1 171 | > soket, 0 kayıp |
| Çalışma zamanı güncellemesinde eklenti kesintisi (systemd) | 28.6–30.4 ms, aynı pid | ölçülmedi | ölçülsün |
| Native / wasmtime, 5 tur ortancası, 4 KiB–4 MiB | 1.37–2.38× | tek tur 0.98× (4 MiB) | > 1 |

## Yeni kararlar
- D-023 Edgeslot bağı kesildi · D-024 günlük kancası · D-025 kendini güncelleme isteğe bağlı (drop-in)
- D-026 lisans AGPL-3.0-only · D-027 Wasm ölçütü 5 dönüşümlü tur · D-028 kapı: devam, Faz 2 macOS GitHub Actions'ta

## Riskler ve açık konular
- VM gürültüsü: Wasm turları tek tek 0.71–2.6× oynuyor; yalnız ortancalar ve aynı koşudaki satırlar kıyaslanır.
- Her baytı tarayan alıcıda yerinde okuma kopyadan yavaş (profillenmedi) → iki okuma kipi belgeli.
- C/Python SDK protokol 3 (kayıpsız konuyu kayıplı okur); güncellemede eklenti devri yok (~30 ms kesinti).
- Public repo: AGPL koruma sağlar ama yayımlanmış sürümler sonradan private yapılsa da AGPL altında kalır.
- macOS: Seatbelt belgesiz; futex eşdeğeri macOS 14.4+; CI makinesinde ölçüm gürültülü olabilir.

## Sıradaki
- faz-2/01 macOS ortamı (GitHub Actions macos-15, public repoda ücretsiz), 02 platform arayüzü, 03 bellek/uyandırma.
- Kullanıcıdan beklenen: yok (marka tescili araştırması kullanıcıda).
