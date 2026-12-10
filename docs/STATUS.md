# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-8/01 Tehdit modeli.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-10 faz-7 faz sonu](reports/2026-12-10-faz-7-faz-sonu.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063), Faz 6 Linux masaüstü (kapı geçti 2026-12-09, D-074), Faz 7 masaüstü akışı (kapı geçti 2026-12-10, D-082)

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
| 7 | Masaüstü akışı ve gömülü kip uyandırıcıları | 6 | tamam |
| 8 | Güvenlik denetimi ve sertleştirme | 7 | aktif |

## Faz 8

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-tehdit-modeli](steps/faz-8/01-tehdit-modeli.md) | bekliyor | |
| [02-bagimlilik-aciklari](steps/faz-8/02-bagimlilik-aciklari.md) | bekliyor | |
| [03-paylasimli-bellek-saldirilari](steps/faz-8/03-paylasimli-bellek-saldirilari.md) | bekliyor | |
| [04-unsafe-denetimi](steps/faz-8/04-unsafe-denetimi.md) | bekliyor | |
| [05-macos-windows-saldirgan](steps/faz-8/05-macos-windows-saldirgan.md) | bekliyor | |
| [06-paket-saldirilari-inceleme](steps/faz-8/06-paket-saldirilari-inceleme.md) | bekliyor | |
| [07-faz8-kapisi](steps/faz-8/07-faz8-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-7/04-faz7-kapisi — tamam (8d68d79, a01d7d5)
- Ne var: scripts/gate_faz7.py (`judge_lossless`, `idle_platforms`, faz 6 kapısını çağırır); desktop_bench.py kaybı kare kimliğiyle sayar (yolda kalan kare kayıp değil)
- Sonraki adımın kullanacağı: docs/plans/faz-8-guvenlik-taslak.md (kullanıcı seçerse docs/steps/faz-8/)
- Çalıştır: `python3 scripts/gate_faz7.py --evidence <dir>`
- Ölçüm: 3/3; lossless 1,03× x86 Xeon 6975P / 1,68× arm64, kayıp 0; macOS 1,13 uyanma/sn, Windows %0,026; gömülü 2 sa 478 öldürme hata 0 (results/2026-12-10-gate-faz7.json)
- Karar: D-082
- Açık/sorun: EPYC 7763'te lossless 0,86/0,88/0,97× (hedef 0,95); kopyasız SDK API'si önerildi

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
