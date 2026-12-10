# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-7/04 Faz 7 kapısı.
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-09 faz-7 ara](reports/2026-12-09-faz-7-ara.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063), Faz 6 Linux masaüstü (kapı geçti 2026-12-09, D-074)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı (Linux; macOS/Windows paketleri ertelendi) | 10 | tamam |
| 5 | Linux üretim sağlamlığı | 6 | tamam |
| 6 | Linux masaüstü | 8 | tamam |
| 7 | Masaüstü akışı ve gömülü kip uyandırıcıları | 6 | aktif |

## Faz 7

| Adım | Durum | Commit |
| --- | --- | --- |
| [01a-kayipsiz-gomulu-host](steps/faz-7/01a-kayipsiz-gomulu-host.md) | tamam | (1bb9458) |
| [01b-sdk-kayipsiz](steps/faz-7/01b-sdk-kayipsiz.md) | tamam | (ac81ed9) |
| [01c-kayipsiz-kiyas](steps/faz-7/01c-kayipsiz-kiyas.md) | tamam | (5ce7356) |
| [02-macos-gomulu-uyandirici](steps/faz-7/02-macos-gomulu-uyandirici.md) | tamam | (c564459) |
| [03-windows-gomulu-uyandirici](steps/faz-7/03-windows-gomulu-uyandirici.md) | tamam | (e09a586) |
| [04-faz7-kapisi](steps/faz-7/04-faz7-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Faz 7 kapısından sonra önerilen faz: güvenlik denetimi ve sertleştirme ([taslak](plans/faz-8-guvenlik-taslak.md), D-080).
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-7/03-windows-gomulu-uyandirici — tamam (e09a586)
- Ne var: platform/windows/child.rs `Waker` (WaitForMultipleObjects: istek olayı + eklenti başına SYNCHRONIZE tanıtıcısı, 63'ten fazlası/açılamayan pid → 5 ms); supervisor hiçbir platformda çalışan eklenti için yoklamaz; proto windows.rs boşta dilim 2→100 ms katlanır; gömülü host slots taraması 5 sn (deneme varken 1 sn, `Supervisor::on_trial`); idle_cost.py Windows (CPU tik + QueryProcessCycleTime + thread başına döngü); embedded_soak medyan ölçütü + 29/59 sn örnekleme
- Sonraki adımın kullanacağı: results/2026-12-10-x86-windows-bosta-gomulu.json, results/2026-12-09-arm64-macos-bosta-gomulu.json, kayıpsız kıyas dosyaları
- Çalıştır: `python3 scripts/idle_cost.py --embedded --seconds 60`
- Ölçüm: Windows x86 (AMD EPYC, CI 48447398078) host %0 CPU (tik), 0,70 Mdöngü/sn (önce 2,6–3,9); eklenti başı 0,23–0,32 Mdöngü/sn (önce 1,24); ölüm fark etme 4 µs
- Karar: D-081
- Açık/sorun: Windows'ta süreç başı bağlam geçişi yetkisiz okunamıyor, bütçe CPU (%0,1); eklentiler boşta ~10 uyanma/sn (dilim), D-071'in 0,5/sn'si Windows'ta tutmuyor

### faz-7/02-macos-gomulu-uyandirici — tamam (c564459)
- Ne var: serveslot-core platform/macos/child.rs (`Waker`: kqueue, eklenti pid'leri EVFILT_PROC/NOTE_EXIT + istek soketi EVFILT_READ); supervisor `next_wakeup` yalnız Windows'ta yoklar; idle_cost.py macOS (proc_pidinfo `pti_csw`/CPU/RSS, `ps` ile eklentiler); macos.yml boşta ölçüm adımı; test `idle_host_notices_a_plugin_exit_at_once`
- Sonraki adımın kullanacağı: aynı `Waker` arayüzü (`new`/`wake`/`wait(pids, timeout, fallback)`), Windows'ta süreç tanıtıcıları + olay
- Çalıştır: `cargo test -p serveslot --test embedded idle_host -- --nocapture`
- Ölçüm: macOS arm64 (Apple M1 sanal, CI 48372649961) gömülü host boşta 1,18 uyanma/sn, %0,075 CPU, eklentiler 0/sn; ölüm fark etme en kötü 0,6 ms (results/2026-12-09-arm64-macos-bosta-gomulu.json)
- Karar: D-079; embedded_soak fd/iş parçacığı ölçütü taban (min) oldu (arm64'te paket döngüsü anına denk gelen tepe)
- Açık/sorun: yok

### faz-7/01c-kayipsiz-kiyas — tamam (5ce7356)
- Ne var: examples/desktop/chain.py (`write_slots(lossless=)`, `Serveslot(lossless=)` → `serveslot_start_lossless`); scripts/desktop_bench.py üçüncü yol `shared_memory_lossless` (sürücü 100 ms dilimlerle bekler); Python SDK `Topic.send_parts`; posterize iki yolda tek okuma/çeviri/yazma; README "Desktop demo"
- Çalıştır: `python3 scripts/desktop_bench.py --seconds 15`
- Ölçüm: 1080p@1000 istek, lossless/soket verimi arm64 736,8/694,1 (1,06×), x86 EPYC 9V74 653,8/636,2 (1,03×), EPYC 7763 471,4/546,5 (0,86×); lossless kayıp 0, kare başı CPU 3,0–4,2 ms (soket 4,2–4,8); lossy 4000–8600 kayıp; aşırı yükte lossless medyan gecikme 26–37 ms (soket 5–6); CI run 48364190631 (+x86 yeniden koşu); results/2026-12-09-*-masaustu-kiyas-kayipsiz*.json
- Karar: D-078 (verim üstünlüğü iddia edilmez)
- Açık/sorun: ilk ölçümde darboğaz posterize'nin fazladan kopyalarıydı (düzeltildi); EPYC 7763'te kalan fark açıklanmadı
