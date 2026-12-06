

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
