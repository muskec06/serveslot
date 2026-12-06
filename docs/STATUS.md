# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-3/07c Windows'ta medya hattı; ACL temizliği; boşta uyandırma.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-06 faz-3 ara-3](reports/2026-12-06-faz-3-ara-3.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 14 | aktif |

## Faz 3

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-windows-ortam](steps/faz-3/01-windows-ortam.md) | tamam | 3d34fd9 |
| [02a-windows-kontrol-kanali-handle](steps/faz-3/02a-windows-kontrol-kanali-handle.md) | tamam | 9c7e66d |
| [02b-windows-sdk](steps/faz-3/02b-windows-sdk.md) | tamam | 51623c0 |
| [02c-windows-cekirdek-surec](steps/faz-3/02c-windows-cekirdek-surec.md) | tamam | 11e356c |
| [02d-windows-serveslotd](steps/faz-3/02d-windows-serveslotd.md) | tamam | 46a0b88 |
| [03-windows-uyandirma](steps/faz-3/03-windows-uyandirma.md) | tamam | 7a53402 |
| [04-windows-sandbox](steps/faz-3/04-windows-sandbox.md) | tamam | 9367db6 |
| [05-windows-sinirlar](steps/faz-3/05-windows-sinirlar.md) | tamam | 87be5ff |
| [05b-windows-c-python-sdk](steps/faz-3/05b-windows-c-python-sdk.md) | tamam | 4017d1b |
| [06a-windows-servis](steps/faz-3/06a-windows-servis.md) | tamam | 612ec7b |
| [06b-windows-paket](steps/faz-3/06b-windows-paket.md) | tamam | 14714f6 |
| [06c-windows-kendini-guncelleme](steps/faz-3/06c-windows-kendini-guncelleme.md) | tamam | 79de9a9 |
| [07a-windows-ipc-kiyas](steps/faz-3/07a-windows-ipc-kiyas.md) | tamam | 6d313bb |
| [07b-windows-dagitim-wasm](steps/faz-3/07b-windows-dagitim-wasm.md) | tamam | 8c30c17 |
| [07c-windows-medya-acl](steps/faz-3/07c-windows-medya-acl.md) | bekliyor | |
| [08-faz3-kapisi](steps/faz-3/08-faz3-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)

## Devir notları (son 3)

### faz-3/07b-windows-dagitim-wasm — tamam (8c30c17)
- Ne var: fanout.rs Windows'ta (AF_UNIX, TCP üzerinden gRPC, olaylı halka; `ring_setup`/`lossless_setup`/`publisher`/`subscriber`), yeni `ring-lossless` dağıtım yolu (K imleç, üretici `joins` ≥ K bekler; tüm platformlar); wasm komutu Windows'ta (süreç satırı `serveslot-process-lossless`); CI adımı "Fan-out and Wasm"
- Sonraki adımın kullanacağı: pipeline/plugin hâlâ `#[cfg(unix)]` (main.rs `other_cmd`); 07a Setup/Listener düzeni
- Çalıştır: Actions "windows"
- Ölçüm: dağıtım 1 MB K=4: kayıpsız konu 34214 MB/s / AF_UNIX 9900 (3,5×, CPU/GB %27), gRPC 2256 (run 47698831699, EPYC 9V74); Wasm: target-cpu=native wasmtime'dan 1,8–4,4× hızlı, taban derleme denk (run 47702022004, EPYC 9V45) (results/2026-12-06-x86-win-{dagitim,dagitim-buf,wasm}.json)
- Karar: D-044; 07b → 07b/07c bölündü
- Açık: servis denetimi v3 geri alma: ilk "runtime 2" pid'i sorguda ölü çıkıyor (geri alma doğru); denetim artık canlı v2 bekler ve tüm v2 başlangıçlarını kaydeder (`rt_v2_starts_after_v3`) — kısa ömürlü v2'nin nedeni 07c'de incelenecek; dağıtımda K=2 düşüşü açıklanmadı

### faz-3/07a-windows-ipc-kiyas — tamam (6d313bb)
- Ne var: serveslot-bench Windows'ta: sys/win.rs (QPC saat, GetProcessTimes, adlandırılmış boru, kill-on-close Job `bind_child`, `set_socket_buffers`), afunix.rs (Winsock AF_UNIX), paths.rs `Setup.addr`/`Listener`/`Producer::connect`/`Consumer::listening`, olaylı halkalar; grpc.rs `start_tcp`/`connect_tcp`; CI adımı "IPC comparison"
- Sonraki adımın kullanacağı: fanout/pipeline/plugin/wasm `#[cfg(unix)]`; wasmtime/extism yalnız Unix bağımlılığı; Windows yolu adresli (`Path::addressed`)
- Çalıştır: Actions "windows" (adım "IPC comparison")
- Ölçüm: EPYC 7763 4 vCPU Server 2025: kayıpsız konu 1 MiB 41482 MB/s / AF_UNIX 7368 (5,6×), 4 MiB 17297 / 8240 (2,1×), 64 KiB 1,7×; CPU/GB 34 %–4× az; gRPC'ye 19–47× (run 47691435223, results/2026-12-06-x86-win-ipc{,-buf}.json)
- Karar: D-043; 07 → 07a/07b bölündü
- Açık: 1 kopyalı halka 4 MiB'de AF_UNIX düzeyinde (7856/8240); servis denetiminde v3 geri alma beklemesi 30→60 s (SCM zinciri uzun sürdü, geri alma doğru)

### faz-3/06c-windows-kendini-guncelleme — tamam (79de9a9)
- Ne var: serveslotd handoff.rs (`launch`, `current_bin`, `is_child`, `watch_stop_event`, `HANDOFF_EXIT`=75, kill-on-close Job); lib.rs Windows başlatıcı dalı, `exec_self` çocukta 75 ile çıkar, `test_fail_hook` (SERVESLOT_TEST_FAIL_VERSION); selfupdate `bin_name()`, `running()`; winservice `file_logger`; prune Windows'ta çalışan sürüm klasörünü atlar
- Sonraki adımın kullanacağı: servis denetimi `scripts/windows_service_check.py` (17 denetim); bench Windows'ta hâlâ derlenmiyor (42 hata, 07)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: servis denetimleri 17/17 (v1 slottan, v2 SCM yeniden başlatmadan devralır, ilk başlangıçta düşen v3 v2'ye geri alınır, sc stop başlatıcı+çalışma zamanı+eklentileri bitirir) (run 47687918236, results/2026-12-06-x86-windows-guncelleme.json); güncellemede eklenti boşluğu ölçülmedi
- Karar: D-042; ACL/profil temizliği 07'ye taşındı
- Açık: SERVESLOT_TEST_FAIL_VERSION ürün kodunda test kancası; konsolda Ctrl+C hâlâ sınanmadı
