

### faz-2/05-macos-sinirlar — tamam (20a8f73)
- Ne var: core/src/platform/macos/limits.rs (`footprint` = proc_pid_rusage phys_footprint, `enforce` her tick'te sınır aşan grubu öldürür → `Exit::OutOfMemory`); Linux `enforce` boş; `limits::FALLBACK_NOTE`; serveslotd macOS'ta derlenir (soyut soket yalnız Linux); testlerde `alive` /proc yerine `ps`; C ABI testi cdylib'i her cargo düzeninde bulur; core/tests/limits.rs
- Sonraki adımın kullanacağı: CI adımı "Test crash isolation"; sdks testi (05b) hâlâ kırmızı
- Çalıştır: Actions "macos"; yerelde `cargo test -p serveslot-core --test limits`
- Ölçüm: macOS 15.8.2 arm64: smoke 3/3, embedded 4/4, runtime_update 1/1 (eklenti boşluğu 133 ms, debug, CI VM), limits 1/1 (results/2026-12-05-arm64-macos-limits.json)
- Karar: D-030 (macOS bellek sınırı çalışma zamanı denetimiyle; CPU sınırı yok)
- Açık: çalışma zamanı SIGKILL ile ölürse macOS'ta eklentiler yetim kalır (PDEATHSIG yok) → 06 launchd'de ele alınacak; tick aralığında aşım olabilir

### faz-2/05b-macos-c-python-sdk — tamam (97b958a)
- Ne var: sdk/c/serveslot_plugin.h (platform bloğu: `SSP__STREAM`, `ssp__wait`/`ssp__wake` futex|ulock, `ssp__recvmsg` + akışta önce 4 bayt uzunluk, SO_NOSIGPIPE, kısmi send döngüsü); sdk/python/serveslot_plugin.py (`_recv_stream`, Darwin'de ctypes `__ulock_*`, `sendall`)
- Sonraki adımın kullanacağı: CI'da tam çekirdek paketi artık zorunlu (macOS'ta hepsi yeşil)
- Çalıştır: Actions "macos"; yerelde `cargo test -p serveslot-core --test sdks`
- Ölçüm: macOS 15.8.2 arm64: sdks 2/2, polyglot 1/1, çekirdek tüm test ikilileri yeşil (results/2026-12-05-arm64-macos-sdks.json)
- Karar: —
- Açık: Python SDK Linux'ta tanınmayan mimaride hâlâ yoklamaya düşer (değişmedi)

### faz-2/06a-macos-servis — tamam (a82a6bf)
- Ne var: packaging/com.serveslot.serveslotd.plist (KeepAlive, günlük dosyası, SERVESLOT_SYSLOG=1); serveslotd/src/launchd.rs (`syslog_sink`, `send`); core platform child `record_plugin`/`forget_plugin`/`stop_leftover` (macOS: `<state>/<ad>/pid` + başlangıç zamanı, Linux: boş); scripts/launchd_check.py; docs/SERVER.md macOS bölümü
- Sonraki adımın kullanacağı: launchd_check.py (`slot`, `heartbeat`, `daemon_pid`, `beat`) — 06b paket/runtime denetimlerini buna ekler
- Çalıştır: macOS'ta `sudo python3 scripts/launchd_check.py --bin target/debug/serveslotd --out x.json` (CI adımı "launchd check")
- Ölçüm: macOS 15.8.2 arm64: launchd 9/9 (results/2026-12-05-arm64-macos-launchd.json)
- Karar: 06 → 06a/06b; günlük kancası syslog(3) (os_log C makrosu, FFI'den kullanışsız)
- Açık: serveslot-bench macOS'ta derlenmiyor (memfd, futex, pipe_with, PDEATHSIG) → 07'de

### faz-2/07b-macos-hat-wasm-kiyas — tamam (2d9faad)
- Ne var: scripts/media_serveslotd.py macOS'ta (`cpu_secs` ps ile, `machine`, dinamik derleme); bench pipeline/fanout JSON'unda `socket_buffers`; wasm `native_build()`; CI bench işine medya hattı, 5 turlu Wasm ve Docker yoklaması; BENCHMARKS macOS alt bölümleri
- Sonraki adımın kullanacağı: results/2026-12-05-arm64-* ve 2026-12-06-arm64-* (kapı bunları ya da CI bench işini kullanır)
- Çalıştır: macos.yml `bench` işi (workflow_dispatch)
- Ölçüm: Apple M1 (Virtual), run 47605597641: serveslotd altında medya hattı 65.8 fps / 16.6 ms CPU / p50 32.1 ms vs Unix soket (4 MiB) 59.9 / 21.5 / 34.6; native wasmtime'dan 1.2–1.8× hızlı (5 tur ortanca); Docker ölçülemedi (VM içinde hipervizör yok)
- Karar: —
- Açık: macOS koşucusu VM, çıplak donanım ölçülmedi

### faz-2/07a-macos-ipc-kiyas — tamam (add2e42)
- Ne var: serveslot-bench macOS'ta (sys.rs `socket_pair`/`pipe`/`sockbuf`, POSIX shm, ulock, seqpacket atlanır); CI `bench` işi (elle tetiklenir); docs/BENCHMARKS.md "macOS (Apple Silicon)"
- Sonraki adımın kullanacağı: macos.yml `bench` işi (07b medya hattı/Wasm adımlarını buna ekler); `SERVESLOT_BENCH_SOCKBUF`
- Çalıştır: `gh api -X POST repos/muskec06/serveslot/actions/workflows/macos.yml/dispatches -f ref=<dal>`
- Ölçüm: Apple M1 (Virtual) 3 vCPU, run 47574471358: halka 64 KiB 25.6 GB/s vs Unix soket 4 MiB tampon 16.6 (varsayılan 0.7), 4 MiB'da eşit, 4 KiB'da soket önde; gRPC'den 4.1–9×; dağıtım K=4 halka 50.1 vs soket 8.5 GB/s (5.9×) (results/2026-12-05-arm64-*kiyas*.json, *dagitim*.json)
- Karar: D-031 (macOS'ta soketler büyütülmüş tamponla da ölçülür; kıyas yalnız aynı iş içinde)
- Açık: macOS tek alıcıda halkanın soket üstünlüğü küçük → konum dağıtım + CPU'ya dayanmalı (kapıda değerlendir); launchd "leftover" denetimi yarışa dayanıklı yapıldı (EOF ile kendiliğinden çıkış da kabul, info'ya yazılır)

### faz-2/06b-macos-paket-guncelleme — tamam (5574adc)
- Ne var: scripts/launchd_check.py (`packages`, `runtime_packages`, `exe_path` lsof, `daemon_runs`, `gap_ms` unified log JSON); packaging/com.serveslot.serveslotd-runtime.plist (`--runtime-root`); docs/SERVER.md macOS paket/güncelleme
- Sonraki adımın kullanacağı: CI "launchd check" adımı (`--stage` ister); 07 serveslot-bench'i macOS'ta derleyecek
- Çalıştır: macOS'ta `sudo python3 scripts/launchd_check.py --bin target/debug/serveslotd --stage target/debug/serveslot-stage --out x.json`
- Ölçüm: macOS 15.8.2 arm64: launchd 16/16; runtime güncellemesinde eklenti boşluğu 178.8 / 64.3 ms (iki koşu, debug, CI VM) (results/2026-12-05-arm64-macos-launchd-paket.json)
- Karar: —
- Açık: imzasız ret denetimi başka anahtara güvenerek yapılır (systemd_check `--trust /tmp` ile anahtarsız dizini sınıyor; aynı düzeltme oraya da uygulanabilir)

## Faz 2 tablosu (kapandı 2026-12-06)

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-macos-ortam](../steps/faz-2/01-macos-ortam.md) | tamam | e2ef2f0 |
| [02a-platform-arayuzu-proto-sdk](../steps/faz-2/02a-platform-arayuzu-proto-sdk.md) | tamam | 5db3ad6 |
| [02b-platform-arayuzu-cekirdek](../steps/faz-2/02b-platform-arayuzu-cekirdek.md) | tamam | 07481fe |
| [03a-macos-bellek-ve-sinyal](../steps/faz-2/03a-macos-bellek-ve-sinyal.md) | tamam | 40e6802 |
| [04-macos-sandbox](../steps/faz-2/04-macos-sandbox.md) | tamam | 3b2b1a8 |
| [05-macos-sinirlar](../steps/faz-2/05-macos-sinirlar.md) | tamam | 20a8f73 |
| [05b-macos-c-python-sdk](../steps/faz-2/05b-macos-c-python-sdk.md) | tamam | 97b958a |
| [06a-macos-servis](../steps/faz-2/06a-macos-servis.md) | tamam | a82a6bf |
| [06b-macos-paket-guncelleme](../steps/faz-2/06b-macos-paket-guncelleme.md) | tamam | 5574adc |
| [07a-macos-ipc-kiyas](../steps/faz-2/07a-macos-ipc-kiyas.md) | tamam | add2e42 |
| [07b-macos-hat-wasm-kiyas](../steps/faz-2/07b-macos-hat-wasm-kiyas.md) | tamam | 2d9faad |
| [08-faz2-kapisi](../steps/faz-2/08-faz2-kapisi.md) | tamam | deeccc2 |

### faz-2/08-faz2-kapisi — tamam (deeccc2)
- Ne var: scripts/gate_faz2.py (9 ölçüt, macOS; launchd_check sudo ile); macos.yml `gate` işi (`inputs.job`: bench|gate|both); large_records.py ve media_serveslotd.py macOS'ta; serveslot-stage `SERVESLOT_BENCH_SOCKBUF`; docs/steps/faz-3/01–08; rapor docs/reports/2026-12-06-faz-2-faz-sonu.md
- Sonraki adımın kullanacağı: macos.yml (windows.yml şablonu), scripts/ci_build.py, gate_faz2.py (gate_faz3 şablonu)
- Çalıştır: `gh api -X POST repos/muskec06/serveslot/actions/workflows/macos.yml/dispatches -f ref=<dal> -f 'inputs[job]=gate'`; Linux: `sudo python3 scripts/gate_faz1.py`
- Ölçüm: macOS (Apple M1 Virtual) gate_faz2 9/9: kayıpsız konu vs soket (4 MiB) 1.9–3.6×, medya CPU 15.7 vs 19.2 ms; Linux (Xeon VM) gate_faz1 9/9 (results/2026-12-06-*-gate-*.json)
- Karar: D-032 (kapı geçti), D-033 (kullanıcı: devam, Faz 3 Windows, GitHub Actions)
- Açık: Linux sdks testi bir kez yük altında 60 s zaman aşımı (tekrarda 6/6 geçti)
