# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-2/07b macOS'ta medya hattı, Wasm ve Docker kıyası.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-05 faz-2 ara (2)](reports/2026-12-05-faz-2-ara-2.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 8 | aktif |
| 3 | Windows | — | bekliyor |

## Faz 2

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-macos-ortam](steps/faz-2/01-macos-ortam.md) | tamam | e2ef2f0 |
| [02a-platform-arayuzu-proto-sdk](steps/faz-2/02a-platform-arayuzu-proto-sdk.md) | tamam | 5db3ad6 |
| [02b-platform-arayuzu-cekirdek](steps/faz-2/02b-platform-arayuzu-cekirdek.md) | tamam | 07481fe |
| [03a-macos-bellek-ve-sinyal](steps/faz-2/03a-macos-bellek-ve-sinyal.md) | tamam | 40e6802 |
| [04-macos-sandbox](steps/faz-2/04-macos-sandbox.md) | tamam | 3b2b1a8 |
| [05-macos-sinirlar](steps/faz-2/05-macos-sinirlar.md) | tamam | 20a8f73 |
| [05b-macos-c-python-sdk](steps/faz-2/05b-macos-c-python-sdk.md) | tamam | 97b958a |
| [06a-macos-servis](steps/faz-2/06a-macos-servis.md) | tamam | a82a6bf |
| [06b-macos-paket-guncelleme](steps/faz-2/06b-macos-paket-guncelleme.md) | tamam | 5574adc |
| [07a-macos-ipc-kiyas](steps/faz-2/07a-macos-ipc-kiyas.md) | tamam | add2e42 |
| [07b-macos-hat-wasm-kiyas](steps/faz-2/07b-macos-hat-wasm-kiyas.md) | bekliyor | |
| [08-faz2-kapisi](steps/faz-2/08-faz2-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)

## Devir notları (son 3)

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

### faz-2/06a-macos-servis — tamam (a82a6bf)
- Ne var: packaging/com.serveslot.serveslotd.plist (KeepAlive, günlük dosyası, SERVESLOT_SYSLOG=1); serveslotd/src/launchd.rs (`syslog_sink`, `send`); core platform child `record_plugin`/`forget_plugin`/`stop_leftover` (macOS: `<state>/<ad>/pid` + başlangıç zamanı, Linux: boş); scripts/launchd_check.py; docs/SERVER.md macOS bölümü
- Sonraki adımın kullanacağı: launchd_check.py (`slot`, `heartbeat`, `daemon_pid`, `beat`) — 06b paket/runtime denetimlerini buna ekler
- Çalıştır: macOS'ta `sudo python3 scripts/launchd_check.py --bin target/debug/serveslotd --out x.json` (CI adımı "launchd check")
- Ölçüm: macOS 15.8.2 arm64: launchd 9/9 (results/2026-12-05-arm64-macos-launchd.json)
- Karar: 06 → 06a/06b; günlük kancası syslog(3) (os_log C makrosu, FFI'den kullanışsız)
- Açık: serveslot-bench macOS'ta derlenmiyor (memfd, futex, pipe_with, PDEATHSIG) → 07'de
