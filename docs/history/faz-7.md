# Faz 7 — eski devir notları

## Faz 7 tablosu (kapı geçti 2026-12-10, D-082)

| Adım | Durum | Commit |
| --- | --- | --- |
| [01a-kayipsiz-gomulu-host](steps/faz-7/01a-kayipsiz-gomulu-host.md) | tamam | (1bb9458) |
| [01b-sdk-kayipsiz](steps/faz-7/01b-sdk-kayipsiz.md) | tamam | (ac81ed9) |
| [01c-kayipsiz-kiyas](steps/faz-7/01c-kayipsiz-kiyas.md) | tamam | (5ce7356) |
| [02-macos-gomulu-uyandirici](steps/faz-7/02-macos-gomulu-uyandirici.md) | tamam | (c564459) |
| [03-windows-gomulu-uyandirici](steps/faz-7/03-windows-gomulu-uyandirici.md) | tamam | (e09a586) |
| [04-faz7-kapisi](steps/faz-7/04-faz7-kapisi.md) | tamam | (8d68d79) |



### faz-7/01a-kayipsiz-gomulu-host — tamam (1bb9458)
- Ne var: serveslot-core bus.rs (`AppFlow`, `APP_CURSOR`, `Bus::with_app`), `Config::app`; serveslot lib.rs (`HostBuilder::lossless`, uygulama okuyucu yuvası, ikinci okuyucu reddi), sdk `cursor_in_use`; ffi.rs (`serveslot_start_lossless`, `serveslot_publisher_set_timeout`, `serveslot_publish` → 1); serveslot.h; EMBEDDING.md "Lossless topics"
- Sonraki adımın kullanacağı: lossless protokol sdk ring.rs'de (`scan`/`wait_room`, katılma `joins`, imleç 0 = boş, `next+1` yazılır); C/Python SDK şu an lossless konuyu kayıplı okur/yazar
- Çalıştır: `cargo test -p serveslot --test embedded lossless`
- Ölçüm: yok (kıyas 01c'de)
- Karar: D-076; adım 01 → 01a/01b/01c bölündü (C/Python SDK'ları kayıpsız değil)
- Açık/sorun: yok

### faz-7/01b-sdk-kayipsiz — tamam (ac81ed9)
- Ne var: sdk/c/serveslot_plugin.h protokol 4 (`ssp__open` akış alanları + katılma, `ssp__moved`, `ssp__scan`, `ssp__wait_room`, `ssp_send_timeout`, `ssp_close` imleci bırakır; `ssp__wait_on/wake_on` kelime + Windows olayı); sdk/python/serveslot_plugin.py protokol 4 (`Topic._wait_room`, `_moved`, `close`, `send(timeout=)`); counter örnekleri özetten sonra konuyu kapatır; tests/sdks.rs `lossless_*` (8'lik halka, yayıncı tam hız, Rust/C/Python)
- Sonraki adımın kullanacağı: invert.c `ssp_send`, posterize.py `send` lossless konuda bekler; chain.py `write_slots`'a `lossless = true` eklenecek
- Çalıştır: `cargo test -p serveslot-core --test sdks lossless`
- Ölçüm: protokol 3 SDK'larıyla aynı test C abonede 1098/2598 kayıp, protokol 4 ile 0 (yerel, root kapsayıcı)
- Karar: D-077
- Açık/sorun: Python'da bellek çiti yok (arm64'te sıralama varsayımı damga kontrolüne dayanır)

### faz-7/01c-kayipsiz-kiyas — tamam (5ce7356)
- Ne var: examples/desktop/chain.py (`write_slots(lossless=)`, `Serveslot(lossless=)` → `serveslot_start_lossless`); scripts/desktop_bench.py üçüncü yol `shared_memory_lossless` (sürücü 100 ms dilimlerle bekler); Python SDK `Topic.send_parts`; posterize iki yolda tek okuma/çeviri/yazma; README "Desktop demo"
- Çalıştır: `python3 scripts/desktop_bench.py --seconds 15`
- Ölçüm: 1080p@1000 istek, lossless/soket verimi arm64 736,8/694,1 (1,06×), x86 EPYC 9V74 653,8/636,2 (1,03×), EPYC 7763 471,4/546,5 (0,86×); lossless kayıp 0, kare başı CPU 3,0–4,2 ms (soket 4,2–4,8); lossy 4000–8600 kayıp; aşırı yükte lossless medyan gecikme 26–37 ms (soket 5–6); CI run 48364190631 (+x86 yeniden koşu); results/2026-12-09-*-masaustu-kiyas-kayipsiz*.json
- Karar: D-078 (verim üstünlüğü iddia edilmez)
- Açık/sorun: ilk ölçümde darboğaz posterize'nin fazladan kopyalarıydı (düzeltildi); EPYC 7763'te kalan fark açıklanmadı

### faz-7/02-macos-gomulu-uyandirici — tamam (c564459)
- Ne var: serveslot-core platform/macos/child.rs (`Waker`: kqueue, eklenti pid'leri EVFILT_PROC/NOTE_EXIT + istek soketi EVFILT_READ); supervisor `next_wakeup` yalnız Windows'ta yoklar; idle_cost.py macOS (proc_pidinfo `pti_csw`/CPU/RSS, `ps` ile eklentiler); macos.yml boşta ölçüm adımı; test `idle_host_notices_a_plugin_exit_at_once`
- Sonraki adımın kullanacağı: aynı `Waker` arayüzü (`new`/`wake`/`wait(pids, timeout, fallback)`), Windows'ta süreç tanıtıcıları + olay
- Çalıştır: `cargo test -p serveslot --test embedded idle_host -- --nocapture`
- Ölçüm: macOS arm64 (Apple M1 sanal, CI 48372649961) gömülü host boşta 1,18 uyanma/sn, %0,075 CPU, eklentiler 0/sn; ölüm fark etme en kötü 0,6 ms (results/2026-12-09-arm64-macos-bosta-gomulu.json)
- Karar: D-079; embedded_soak fd/iş parçacığı ölçütü taban (min) oldu (arm64'te paket döngüsü anına denk gelen tepe)
- Açık/sorun: yok

### faz-7/03-windows-gomulu-uyandirici — tamam (e09a586)
- Ne var: platform/windows/child.rs `Waker` (WaitForMultipleObjects: istek olayı + eklenti başına SYNCHRONIZE tanıtıcısı, 63'ten fazlası/açılamayan pid → 5 ms); supervisor hiçbir platformda çalışan eklenti için yoklamaz; proto windows.rs boşta dilim 2→100 ms katlanır; gömülü host slots taraması 5 sn (deneme varken 1 sn, `Supervisor::on_trial`); idle_cost.py Windows (CPU tik + QueryProcessCycleTime + thread başına döngü); embedded_soak medyan ölçütü + 29/59 sn örnekleme
- Sonraki adımın kullanacağı: results/2026-12-10-x86-windows-bosta-gomulu.json, results/2026-12-09-arm64-macos-bosta-gomulu.json, kayıpsız kıyas dosyaları
- Çalıştır: `python3 scripts/idle_cost.py --embedded --seconds 60`
- Ölçüm: Windows x86 (AMD EPYC, CI 48447398078) host %0 CPU (tik), 0,70 Mdöngü/sn (önce 2,6–3,9); eklenti başı 0,23–0,32 Mdöngü/sn (önce 1,24); ölüm fark etme 4 µs
- Karar: D-081
- Açık/sorun: Windows'ta süreç başı bağlam geçişi yetkisiz okunamıyor, bütçe CPU (%0,1); eklentiler boşta ~10 uyanma/sn (dilim), D-071'in 0,5/sn'si Windows'ta tutmuyor

### faz-7/04-faz7-kapisi — tamam (8d68d79, a01d7d5)
- Ne var: scripts/gate_faz7.py (`judge_lossless`, `idle_platforms`, faz 6 kapısını çağırır); desktop_bench.py kaybı kare kimliğiyle sayar (yolda kalan kare kayıp değil)
- Sonraki adımın kullanacağı: docs/plans/faz-8-guvenlik-taslak.md (kullanıcı seçerse docs/steps/faz-8/)
- Çalıştır: `python3 scripts/gate_faz7.py --evidence <dir>`
- Ölçüm: 3/3; lossless 1,03× x86 Xeon 6975P / 1,68× arm64, kayıp 0; macOS 1,13 uyanma/sn, Windows %0,026; gömülü 2 sa 478 öldürme hata 0 (results/2026-12-10-gate-faz7.json)
- Karar: D-082
- Açık/sorun: EPYC 7763'te lossless 0,86/0,88/0,97× (hedef 0,95); kopyasız SDK API'si önerildi
