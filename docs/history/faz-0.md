# Faz 0 — eski devir notları

### faz-0/01-iskelet — tamam (ba08387)
- Ne var: Cargo workspace; crates/hostslotd (lib: `server_config`, `check`, `start`, `run`; ikili `hostslotd check|run`), crates/hostslot-bench (boş iskelet), tests/smoke.rs (iki eklentili zincir, öldürülen yalnız kendisi yeniden başlar)
- Sonraki adımın kullanacağı: `hostslotd::start(dir, Config) -> (Supervisor, warnings)`; demo ikilileri `hostslot-demo-source/sink` (8 baytlık `demo/count`)
- Çalıştır: `bash scripts/check.sh`
- Ölçüm: yok
- Karar: D-006 (git CLI ile çekme; demo eklentiler hostslotd paketinde). Edgeslot rev 67939ab1 sabit.
- Açık/sorun: Edgeslot API'sinde eksik yok (run döngüsü main.rs'te, lib'de değil; hostslotd kendi döngüsünü kopyaladı — ileride Edgeslot'a `run_loop` taşınabilir). Self-update (`--runtime-root`) sarılmadı. Yerel rustc 1.97; Edgeslot 1.100.1'e sabitli ama rust-version 1.80, sorun yok.

### faz-0/02-kiyas-duzenegi — tamam (0036f81)
- Ne var: crates/hostslot-bench (paths.rs: `Path`, `Producer`, `Consumer`; sys.rs: getrusage/futex), scripts/bench_ipc.sh, tests/quick.rs
- Sonraki adımın kullanacağı: `Path` enum'a yeni yol + `Producer::send`/`Consumer::recv`; kayıt biçimi `seq|stamp|gövde`, JSON `points[]`
- Çalıştır: `bash scripts/bench_ipc.sh` (~2.5 dk)
- Ölçüm (results/2026-12-04-x86-ipc-kiyas.json, Xeon 2.3 GHz 4 vCPU VM, medyan, azami hız): 4K halka 6.4–6.5 GB/s, en iyi std (pipe) 3.0; 64K ring-copy 13.6 / seqpacket 7.8; 1M 12.6 / stream 5.9; 4M shm-inplace 16.7, Edgeslot halkası 7.6–7.8, stream 4.0. CPU/GB halkada 2–4 kat az.
- Üstün olmayan: sabit hızda (4K–64K) CPU ve p50 hepsinde eşit (uyanma baskın); azami yükte halkanın p50'si 1M/4M'de soketten kötü (8 yuvalık kuyruk derinliği); 4M'de RSS 35–39 MB vs 6 MB; `send_with` (yerinde doldurma) 64K–1M'de ring-copy'den yavaş, nedeni araştırılmadı; VM gürültüsü min–maks ±%30.
- Karar: D-007. Açık (Edgeslot'ta yapılacak): manifest kayıt sınırı 64 KB; yerinde okuma (kopyasız) API'si yok; halka kayıplı, geri basınç yok. Kopyasız okuma 4M'de 2.2 kat fark ediyor.

### faz-0/03a-kiyas-grpc — tamam (056a0b6)
- Ne var: hostslot-bench/src/grpc.rs (`GrpcServer`, `GrpcClient`), build.rs (protoc'suz kod üretimi), `Path::GrpcUnary/GrpcStream`, `Producer::finish`, scripts/bench_rakip.sh. 03 adımı 03a/03b/03c'ye bölündü.
- Sonraki adımın kullanacağı: yeni rakip = `Path` + `Producer`/`Consumer` kolu; `--paths` ile seçilir
- Çalıştır: `bash scripts/bench_rakip.sh` (~4.5 dk)
- Ölçüm (results/2026-12-04-x86-rakip-kiyas.json, aynı VM, azami hız medyan): Edgeslot halkası gRPC akışına göre 4K'da ~8 kat (6.2 vs 0.76 GB/s), 64K ~5 kat, 1M ~4.8 kat, 4M ~2 kat (shm-inplace ~4 kat); CPU/GB 3–10 kat az. Tekli gRPC 4K'da 32 MB/s (~130 µs/çağrı), 10k kayıt/s'ye çıkamıyor. Sabit hız p50: 1M'de halka 0.2 ms vs gRPC ~1 ms.
- Üstün olmayan: 4M'de RSS halka 36–40 MB vs gRPC 10–17 MB (akış üreticisi azami yükte 49 MB); azami yükte 4M p50 halkada 5.6 ms vs tekli gRPC 2.7 ms (kuyruk derinliği). Bu oturumda 4M ölçümleri 02'den gürültülü (VM).
- Karar: D-008. Açık: Docker 03c'de; dockerd bu makinede elle başlatılabiliyor (cgroup v1).

### faz-0/03b-kiyas-wasm — tamam (9f97cc9)
- Ne var: hostslot-bench `wasm` alt komutu (src/wasm.rs: `Raw`, `Ext`, `in_process`), src/filter_fn.rs (native+konuk ortak), guest/ (raw, extism; workspace dışı), scripts/bench_wasm.sh, `HOSTSLOT_BENCH_WORK=filter`
- Çalıştır: `bash scripts/bench_wasm.sh` (~8 dk, iki native derleme dahil)
- Ölçüm (results/2026-12-04-x86-wasm-kiyas{,-cpu-native}.json, aynı VM): hesap 64K: native temel 3.3 µs, native AVX 1.7, wasmtime 2.6, Extism 88 µs (PDK girdiyi host çağrılarıyla okuyor, ~750 MB/s tavan). wasmtime kopya giriş/çıkış 4M'de +0.64 ms. Süreç dışı eklenti (shm-inplace) 4M'de 0.59 ms/kayıt vs wasmtime-full 0.90; 4K'da 1.3 µs vs 0.38 (WASM önde).
- Üstün olmayan: x86-64 temel native, wasmtime simd128'den hızlı değil; 4K–64K'da süreç içi WASM çağrısı süreç dışı eklentiden ucuz. Süreç yolu üretici doldurma+checksum da içeriyor (bire bir aynı iş değil, notta yazılı).
- Karar: D-009 (ad), D-010. Ara rapor yazıldı. Eski devir notu docs/history/faz-0.md'ye taşındı.

### faz-0/03c-kiyas-docker — tamam (abfe1ad)
- Ne var: crates/hostslot-stage (src/sink; bus veya `--socket`), scripts/docker_compare.py (statik derleme, scratch imaj, dockerd'yi gerekirse başlatır)
- Sonraki adımın kullanacağı: `hostslot-stage` iki aşamalı zincir; statik ikililer target/static/
- Çalıştır: `sudo python3 scripts/docker_compare.py --out results/<tarih>-x86-docker-kiyas.json` (~40 sn)
- Ölçüm (results/2026-12-04-x86-docker-kiyas.json, aynı VM, 64 KB × 1000/s, 3 tekrar medyan): ilk kayda 5.7 vs 297 ms; toplam RSS 5.6 vs 190 MB (daemon'sız konteynerler 24.7 MB; daemon'lar boşta 153 MB); CPU 0.050 vs 0.065 s/s.
- Üstün olmayan: bu yükte gecikme eşit (p50 45 vs 47 µs, p99 128 vs 145). Docker tarafı soket kullanıyor (konteynerlerde shm denenmedi). Podman yok: ölçülmedi.
- Açık: dockerd bu makinede cgroup v1 ile elle başlıyor; betik kendisi başlatıyor.


### faz-0/04a-sunucu-systemd — tamam (6541c17)
- Ne var: hostslotd/src/systemd.rs (`notify`, `watchdog_interval`, `Journal`, `LogFollower`), lib.rs `run` (READY/STATUS/WATCHDOG/STOPPING, journald aktarımı), packaging/hostslotd.service, docs/SERVER.md, scripts/systemd_check.py, hostslot-stage `ticker`/`crash`. 04 adımı 04a/04b'ye bölündü.
- Sonraki adımın kullanacağı: systemd_check.py'deki kapsayıcı düzeneği (ubuntu:24.04 + systemd 255, privileged, cgroupns=host)
- Çalıştır: `sudo python3 scripts/systemd_check.py --out results/<tarih>-x86-systemd-check.json` (~30 sn)
- Ölçüm: start→READY 68 ms, stop 87–89 ms (4 eklenti, aynı VM); 9/9 kontrol geçti.
- Karar: D-011; varsayılan durum klasörü /var/lib/hostslot/state.
- Açık: makine cgroup v1 → eklenti başına cgroup v2 (Delegate=yes) sınanmadı; çalışırken eklenen eklentinin ilk satırları journald'a gitmeyebilir (izleme ilk görüldüğü yerden başlar).

### faz-0/04b-sunucu-yuk — tamam (24d4dd3)
- Ne var: scripts/load_test.py (100 eklenti: 45 src→sink çifti 4 KB×100/s, 9 ticker, 1 çöken; NOTIFY_SOCKET ile READY; örnekleme + eğim)
- Çalıştır: `sudo python3 scripts/load_test.py --duration 3660 --out results/<tarih>-x86-sunucu-yuk.json`
- Ölçüm (results/2026-12-04-x86-sunucu-yuk.json, aynı VM, cgroup v1): READY 200 ms; hostslotd RSS 3.9 MB, 111 iş parçacığı, 348 fd; ağaç PSS 19.6 MB (eklenti başına ~0.16 MB PSS, ~1.25 MB RSS). 1 saat: hostslotd RSS 3900→3988 KB (düzleşiyor), fd/iş parçacığı sabit, ağaç PSS +77 KB; 329 çöküş-yeniden başlatma, diğer eklentilerde 0; alıcılarda kayıp 0.
- Açık: journald açıkken ve cgroup v2'de ölçülmedi.

### faz-0/05-gomulu-kip — tamam (f1b749d)
- Ne var: crates/hostslot (`Host::builder().config().start()`, `publisher`, `subscriber`, `events`, `Event`; ffi.rs C ABI + include/hostslot.h), bin `hostslot-demo-relay`, `hostslot-demo-frames`, tests/embedded.rs (3 test), scripts/embedded_demo.sh
- Ölçüm (results/2026-12-04-x86-gomulu.json, 64 KB × 1000 fps, 10 000 çerçeve, 2000'de bir çöküş): 4 yeniden başlatma, her biri ~22 ms (20 ms backoff + ~2 ms), çöküş başına 26.5 çerçeve kayıp (toplam %1.06), çıktı hatası 0, uygulama ayakta; p50 72 µs.
- Karar: D-012. Açık: uygulama yayıncısı manifestte yok (abonesi olan konu "yayıncı yok" uyarısıyla açılıyor); C ABI hata metni yok (taslak).

### faz-0/06-faz0-kapisi — tamam (8108664)
- Kapı 6/6 geçti (results/2026-12-04-x86-gate-faz0.json); faz raporu docs/reports/2026-12-04-faz-0-faz-sonu.md; karar devam (D-013).

## Faz 0 tablosu

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-iskelet](steps/faz-0/01-iskelet.md) | tamam | ba08387 |
| [02-kiyas-duzenegi](steps/faz-0/02-kiyas-duzenegi.md) | tamam | 0036f81 |
| [03a-kiyas-grpc](steps/faz-0/03a-kiyas-grpc.md) | tamam | 056a0b6 |
| [03b-kiyas-wasm](steps/faz-0/03b-kiyas-wasm.md) | tamam | 9f97cc9 |
| [03c-kiyas-docker](steps/faz-0/03c-kiyas-docker.md) | tamam | abfe1ad |
| [04a-sunucu-systemd](steps/faz-0/04a-sunucu-systemd.md) | tamam | 6541c17 |
| [04b-sunucu-yuk](steps/faz-0/04b-sunucu-yuk.md) | tamam | 24d4dd3 |
| [05-gomulu-kip](steps/faz-0/05-gomulu-kip.md) | tamam | f1b749d |
| [06-faz0-kapisi](steps/faz-0/06-faz0-kapisi.md) | tamam | 8108664 |

### faz-0/06-faz0-kapisi — tamam (8108664)
- Ne var: scripts/gate_faz0.py (IPC/gRPC/WASM kıyasları yeniden, 100 eklenti, systemd, gömülü kip), docs/steps/faz-1/ (10 adım), faz raporu
- Çalıştır: `sudo python3 scripts/gate_faz0.py` (~8 dk)
- Ölçüm (results/2026-12-04-x86-gate-faz0.json): ≥64 KB halka std IPC'den 1.8–6.9, gRPC'den 3.7–21 kat hızlı, CPU/GB 2–6 kat az; native AVX wasmtime'dan 1.1–1.8 kat (temel derleme 0.8–0.9); 100 eklenti READY 161 ms; systemd 9/9; gömülü kip 4 çöküşte ayakta.
- Karar: D-013 devam. Faz 0 tablosu ve notları docs/history/faz-0.md'de.
- Açık: kapı betiği WASM sonuç dosyalarını eziyordu, düzeltildi (yayımlanmış dosyalar git'ten geri alındı).
