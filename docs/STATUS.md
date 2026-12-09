# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-6/06 Faz 6 kapısı.
**Rapor sayacı:** 3/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-08 faz-6 ara](reports/2026-12-08-faz-6-ara.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı (Linux; macOS/Windows paketleri ertelendi) | 10 | tamam |
| 5 | Linux üretim sağlamlığı | 6 | tamam |
| 6 | Linux masaüstü | 6 | aktif |

## Faz 6


| Adım | Durum | Commit |
| --- | --- | --- |
| [01-kullanici-oturumu](steps/faz-6/01-kullanici-oturumu.md) | tamam | e2cc3ec |
| [02-kok-olmadan-yalitim](steps/faz-6/02-kok-olmadan-yalitim.md) | tamam | 73d39ca |
| [03a-gomulu-kurma-durum](steps/faz-6/03a-gomulu-kurma-durum.md) | tamam | b24f36b |
| [03b-gomulu-dayaniklilik](steps/faz-6/03b-gomulu-dayaniklilik.md) | tamam | ef41baf |
| [04a-masaustu-uygulama](steps/faz-6/04a-masaustu-uygulama.md) | tamam | 9765ed7 |
| [04b-masaustu-kiyas](steps/faz-6/04b-masaustu-kiyas.md) | tamam | f338a08 |
| [05-bosta-maliyet](steps/faz-6/05-bosta-maliyet.md) | tamam | e8d90c6 |
| [06-faz6-kapisi](steps/faz-6/06-faz6-kapisi.md) | bekliyor | |
## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-6/05-bosta-maliyet — tamam (e8d90c6, düzeltme e502779)
- Ne var: serveslotd ana döngüsü olaylarla uyanır (lib.rs `wake::Wake`: SIGCHLD/SIGTERM/SIGINT öz-borusu + durum soketi poll'u, en çok `IDLE_MAX` 1 sn); `Supervisor::next_wakeup(soon)` (geri çekilme, kararlılık süresi, toplanan grup; Linux dışında hep yakın); `ControlSocket::fd`; scripts/idle_cost.py (10 boşta eklenti, uyanma/CPU/RSS + 20 sn SIGSTOP/SIGCONT); linux.yml `idle-cost` (kullanıcı + sistem)
- Çalıştır: `python3 scripts/idle_cost.py` (root ile sistem kipi)
- Ölçüm: serveslotd boşta 19,9 → 1,0 uyanma/sn (önceki sürüm, root, yerel kapsayıcı), CPU %0,017, RSS 3744–3816 KB x86 (Xeon 6975P-C), 3248–3252 KB arm64; eklenti uyanması 0; duraklatma sonrası yeniden başlatma yok; 4/4 koşu 7/7; CI run 48251206902; results/2026-12-09-{x86,arm64}-bosta-{kullanici,sistem}.json
- Karar: D-071 (bütçeler)
- Ek: gömülü `Host` de pidfd + istek borusu ile bekler (`platform::child::Waker`, D-072): boşta 193,6 → 1,0 uyanma/sn, CPU %0,85 → %0,05 (root, yerel kapsayıcı); `idle_cost.py --embedded`
- Açık/sorun: macOS/Windows gömülü kip 5 ms yoklamada; gerçek askıya alma (BOOTTIME) donanım ister, SIGSTOP benzetimi yapıldı

### faz-6/04b-masaustu-kiyas — tamam (f338a08)
- Ne var: examples/desktop/chain.py (ortak C ABI + slot yazımı), filtrelerde `--stdio` kipi (u32 uzunluk + kayıt); scripts/desktop_bench.py (aynı sürücü/kare/hız, paylaşımlı bellek vs socketpair; 5 yapılandırma); linux.yml desktop-demo'da kıyas adımı; README "Desktop demo"
- Çalıştır: `python3 scripts/desktop_bench.py --seconds 15`
- Ölçüm: 30–60 kare/sn'de iki yol eşit (medyan gecikme 1080p 4,2–5,0 ms); p99 çoğunlukla bellekte düşük, kare başına CPU arm64'te ≤%18 az, x86'da ±%5; 1000 istekte soket 405/sn, bellek 318–331/sn (kayıplı halka önceki aşamanın işini boşa harcatır); x86 Xeon 6975P-C, arm64; CI run 48183598953; results/2026-12-08-{x86,arm64}-masaustu-kiyas.json
- Karar: D-070
- Açık/sorun: aşırı yükte kayıplı konu israf eder → gerekirse lossless konu (geri basınç) seçeneği örnekte denenebilir

### faz-6/04a-masaustu-uygulama — tamam (9765ed7)
- Ne var: examples/desktop/app.py (Tk penceresi, libserveslot C ABI'si ctypes ile; 320×240 gri kare, 30 kare/sn; eklenti başına "Crash" = SIGABRT, şerit + notify-send bildirimi), invert.c (C), posterize.py (Python), zincirin Rust ucu serveslot-demo-relay; scripts/desktop_demo_check.py (Xvfb, 9 ölçüt); linux.yml `desktop-demo`; EMBEDDING.md "Desktop demo"
- Sonraki adımın kullanacağı: aynı zincir ve kayıt düzeni (16 bayt başlık seq|zaman + 76800 piksel) soket eşine taşınır
- Çalıştır: `python3 scripts/desktop_demo_check.py`
- Ölçüm: 9/9 iki mimaride; 30 sn'de 3 çökme, kayıp 13 kare, geri dönüş 0,16–0,20 sn, 28,1 kare/sn x86 (Xeon 6975P-C), 28,7 arm64; CI run 48171631532; results/2026-12-08-{x86,arm64}-masaustu.json
- Karar: D-069 (Python + Tk)
- Açık/sorun: Rust eklentisi dışarıdan SIGSEGV'i yutar (std yığın taşması işleyicisi) → çökme SIGABRT ile
