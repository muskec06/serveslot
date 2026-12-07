# Faz 3 devir notları (arşiv)

### faz-3/01-windows-ortam — tamam (3d34fd9)
- Ne var: .github/workflows/windows.yml (windows-2025, ci_build.py ile crate başına derleme, makine bilgisi); docs/plans/windows-kirilma.md (envanter + yetki=handle tasarımı)
- Sonraki adımın kullanacağı: windows.yml (testler buraya eklenir); yerelde `cargo check --target x86_64-pc-windows-msvc -p <crate>`
- Çalıştır: `gh api -X POST repos/muskec06/serveslot/actions/workflows/windows.yml/dispatches -f ref=<dal>`
- Ölçüm: Windows Server 2025 (10.0.26100, 4 vCPU AMD): 7/7 crate proto'nun açık "desteklenmiyor" hatasında duruyor (results/2026-12-06-x86-windows-ortam.json)
- Karar: D-034 (handle çoğaltma, adlandırılmış boru kontrol kanalı, windows-sys)
- Açık: soket aracılığı (`Connect`) WSADuplicateSocketW ister; gpio Windows'ta yok

### faz-3/02a-windows-kontrol-kanali-handle — tamam (9c7e66d)
- Ne var: proto/src/os.rs (`OwnedFd`/`BorrowedFd`/`AsFd` Unix'te std, Windows'ta handle); proto/platform/windows.rs (`control_pair` adlandırılmış boru + istemci pid denetimi, `shared_memory(_ro)` bölüm + FILE_MAP_READ, `set_peer`/`forget_peer`/`duplicate_for`/`received_handle`, `wait` geçici yoklama); wire.rs Windows çerçevesi (mesaj + u8 sayı + u64 handle'lar)
- Sonraki adımın kullanacağı: `serveslot_proto::os::*` (sdk/core `std::os::fd` yerine); 02c her eklenti kanalı için `platform::set_peer(sock, süreç)` ve kapanışta `forget_peer`
- Çalıştır: Actions "windows" (`cargo test -p serveslot-proto`); yerelde `cargo clippy --target x86_64-pc-windows-msvc -p serveslot-proto --all-targets`
- Ölçüm: Windows Server 2025: proto 9/9 (çocuk süreç salt-okur bölümü alıp okudu, yazılabilir eşleyemedi) (run 47641467907)
- Karar: 02a → 02a proto / 02b SDK / 02c çekirdek; çerçeve D-034'te
- Açık: eşzamanlı okuma+yazma aynı boru ucunda Windows'ta sıralanır (eşzamanlı G/Ç yok); bugün kanal istek/yanıt, sorun değil

### faz-3/02b-windows-sdk — tamam (51623c0)
- Ne var: sdk map.rs (`map`/`unmap` mmap|MapViewOfFile, `inherited_fd(i64)` fd|handle), sys.rs (`write`/`read`/`packet_call`), client/ring/devices `serveslot_proto::os`; proto `platform::packet_pair` (Windows mesaj kipli boru); Windows'ta `Client::connect` Unsupported
- Sonraki adımın kullanacağı: 02c sahte cihaz kanalı için Windows'ta `platform::packet_pair`; eklentiye `SERVESLOT_CONTROL_FD`=handle değeri (onluk)
- Çalıştır: Actions "windows" (`cargo test -p serveslot-proto -p serveslot-sdk`)
- Ölçüm: Windows Server 2025: proto 10/10, sdk 12/12 + doctest (run 47646110402); Linux A/B (Xeon VM) fanout K=4 ve medya hattı ±%5 içinde (en büyük −3.8 %; results/2026-12-06-x86-ab-windows-sdk.json)
- Karar: —
- Açık: aracılı TCP (`connect`) Windows'ta WSADuplicateSocketW ister (02c)

### faz-3/02c-windows-cekirdek-surec — tamam (11e356c)
- Ne var: platform/unix_group.rs ve platform/windows/{child,limits,sandbox}.rs (`Group`: pid, `terminate`/`kill`/`reap`/`reap_blocking`; Windows `spawn(Spawn)` askıda CreateProcessW + handle listesi + Job); supervisor `Launch` + `launch_plugin` (Unix/Windows); osutil.rs; control `serve` kapanışta `forget_peer`; manifest yol denetimi `Path::is_absolute`
- Sonraki adımın kullanacağı: `crate::platform::Group`, `platform::child::spawn`; Windows sanal alan/sınır yer tutucuları (`Support::missing` = "AppContainer (faz-3/04)")
- Çalıştır: Actions "windows" (`cargo test -p serveslot-core --lib --test bus`)
- Ölçüm: Windows Server 2025: core lib 38/38, bus 2/2 (çöken abone yalnız kendisi yeniden başladı) (run 47648581365, results/2026-12-06-x86-windows-cekirdek.json)
- Karar: D-035 (Job nesnesi = eklenti grubu); 02c → 02c çekirdek / 02d serveslotd+gömülü
- Açık: aracılı TCP Windows'ta yok (WSADuplicateSocketW); yumuşak durdurma yok; Windows'ta symlink yetki ister (06)

### faz-3/02d-windows-serveslotd — tamam (46a0b88)
- Ne var: serveslotd service_none.rs (Windows'ta systemd/syslog kancaları boş), `exec_self` Windows'ta açık hata, `DEFAULT_STATE_DIR` C:\ProgramData\Serveslot\state; serveslot `serveslot_proto::os`; demo-frames `EXE_SUFFIX`; testlerde `taskkill`/`tasklist` yardımcıları
- Sonraki adımın kullanacağı: Windows CI adımı `cargo test --no-fail-fast -p serveslot-core -p serveslotd -p serveslot`; Unix'e bağlı test dosyaları `#![cfg(unix)]` + hangi adımda açılacağı yorumu
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: smoke 3/3 (taskkill edilen kaynak yalnız kendisi yeniden başladı), embedded 3/3, devices 3/3, bus 2/2, core 38/38 (run 47651204307, results/2026-12-06-x86-windows-serveslotd.json)
- Karar: —
- Açık: Ctrl+C ile kapanış (signal-hook SIGINT) Windows'ta sınanmadı → 06 servis; sandbox/limits/sdks/package testleri 04/05/05b/06'da açılacak

### faz-3/03-windows-uyandirma — tamam (7a53402)
- Ne var: proto windows.rs (`event`, `set_event`, `register_waker`/`unregister_waker`, olaylı `wait`/`wake_all`, kayıtsızsa `poll`); sdk ring `Publisher/Subscriber::from_handles(ring, signal, Events, info)`, `Shared` Drop'ta kaydı siler; core bus `Topic::event_fds`, Granted Windows'ta 4 handle; stage soket kipi `mod sock` (Windows'ta Unsupported)
- Sonraki adımın kullanacağı: olaylar adsız handle (AppContainer'a DuplicateHandle ile geçer); bench'in kendi belleği kayıtsız → yoklar (07'de olay eklenmeli)
- Çalıştır: Actions "windows" (`cargo test --no-fail-fast -p serveslot-core -p serveslotd -p serveslot -p serveslot-stage`)
- Ölçüm: Windows Server 2025: large 2/2 (4 MiB kayıt; kayıpsız 1 MiB 300 kayıt, lost 0), proto 11/11, bus/smoke/embedded yeşil (run 47652713761, results/2026-12-06-x86-windows-uyandirma.json); gecikme/CPU ölçülmedi (07)
- Karar: D-036
- Açık: 2 ms dilim boşta bekleyen başına ~500 uyanma/s → 07'de CPU ölçülecek; stage soket kipi Windows AF_UNIX ile 07'de

### faz-3/04-windows-sandbox — tamam (9367db6)
- Ne var: platform/windows/sandbox.rs (`probe` tek sefer, `profile` kilitli, `grant`/`grant_if_allowed` ACL, `Container{sid, capabilities}`, `profile_name`); child.rs öznitelik listesine `SECURITY_CAPABILITIES`, AppContainer'da `LOCALAPPDATA`; tüm platformlarda `Rules.name` = "<eklenti>:<çalışma klasörü>"; testee Windows ağ/süreç yoklaması
- Sonraki adımın kullanacağı: Job nesnesi `child::spawn` içinde (05'te sınırlar oraya); eklentiler artık varsayılan olarak AppContainer'da
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: sandbox 4/4 (izinsiz dosya err5, izinsiz TCP err10013, izinsiz UDP yanıtsız), bus/devices/smoke/embedded/large AppContainer'da yeşil (run 47662467083, results/2026-12-06-x86-windows-sandbox.json); başlatma maliyeti ölçülmedi (test süresi large 2.6→4.4 s)
- Karar: D-037
- Açık: ACL girdileri yollarda kalır (eklenti kaldırılınca temizlik 06); sistem çağrısı süzgeci yok; ağ testi 1.1.1.1'e bağlı (internetsiz makinede online kısmı düşer)

### faz-3/05-windows-sinirlar — tamam (87be5ff)
- Ne var: platform/windows/limits.rs (`Prepared{memory_limit, cpu_rate, port}`, `prepare`, `attach`, `oom_kills`, `enforce`); child.rs `new_job(limits)`; testee `spin` kipi (Windows'ta `GetProcessTimes` ile CPU ms); tests/limits.rs Windows'ta açık + `cpu_percent_caps_a_spinning_plugin`
- Sonraki adımın kullanacağı: `Spawn.limits`; Job tamamlama portu slot başına (06 servis kapanışında da kullanılabilir)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: bellek aşımı → OutOfMemory, uyarı yok; cpu_percent=20 ile 2000 ms dönen eklenti 484 ms CPU aldı (tek örnek; run 47666938959, results/2026-12-06-x86-windows-sinirlar.json)
- Karar: D-038
- Açık: bellek sınırı taahhüt (commit) belleği, Linux'taki RSS değil; ayırma reddi eklentide hata olarak da görünebilir

### faz-3/05b-windows-c-python-sdk — tamam (4017d1b)
- Ne var: sdk/c/serveslot_plugin.h platform katmanı (`ssp__send_frame`, `ssp__recv_raw`, `ssp__map`, `ssp__wait/wake(topic)`, `ssp_handle`, Windows'ta `notify_event`); sdk/python `_k32` ctypes, `_map_view`, `Topic._wait`; örneklerde `sleep_us`/`idle`; sdks ve polyglot testleri Windows'ta (clang, python.exe + betik argümanı)
- Sonraki adımın kullanacağı: testlerde `allow_app_containers(prefix)` (icacls *S-1-15-2-1); C/Python'da lossless imleç yok (release olayı kapatılır)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: sdks 2/2 (1500 kayıt, gaps=0 lost=0), polyglot 1/1 (300×4 KiB, bad 0, c1b2) (run 47672892229, results/2026-12-06-x86-windows-c-python-sdk.json); hız ölçülmedi (07)
- Karar: D-039
- Açık: `ssp_connect`/`Client.connect` Windows'ta yok (aracılı soket 06/sonra); cl.exe desteklenmiyor

### faz-3/06a-windows-servis — tamam (612ec7b)
- Ne var: serveslotd winservice.rs (`dispatch(Job)`, `service_main`, `handler` STOP/SHUTDOWN, `eventlog_sink`, `report`, `env_sink`); main.rs `parse_run` + `service run` alt komutu; service_none `syslog_sink` = olay günlüğü (SERVESLOT_EVENTLOG=1); scripts/windows_service_check.py + CI adımı
- Sonraki adımın kullanacağı: servis günlüğü `<state>\serveslotd.log` ("<ad> Running { pid: N }" satırları); `exec_self` Windows'ta hâlâ hata döner (06b)
- Çalıştır: Actions "windows" (adım "Windows service")
- Ölçüm: Windows Server 2025: servis denetimleri 9/9 (SCM başlatır, olay günlüğünde 17 ticker satırı, taskkill edilen eklenti yalnız kendisi, öldürülen serveslotd SCM ile döner ve eski eklenti kalmaz, sc stop hepsini durdurur) (run 47680491213, results/2026-12-06-x86-windows-servis.json)
- Karar: D-040; adım 06a/06b diye bölündü
- Açık: olay kaynakları kayıtsız (Event Viewer "açıklama bulunamadı" notu); konsolda Ctrl+C sınanmadı

### faz-3/06b-windows-paket — tamam (14714f6)
- Ne var: osutil `write_pointer`/`read_pointer` (Windows'ta işaretçi dosya), `rename` (Windows'ta reddi 5 s yeniden dener), `write_synced`; install `read_link` pub; güven/slot varsayılanları C:\ProgramData\Serveslot\...; package testi Windows'ta; servis denetimine paket bölümü
- Sonraki adımın kullanacağı: `install::read_link(slot, "current")`; selfupdate trial dosyası artık Windows'ta yazılabiliyor; `exec_self` Windows'ta hâlâ hata (06c)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: package 1/1, servis denetimleri 12/12 (imzalı v1 çalışır, çöken v2 geri alınır, güvenilmeyen imza reddedilir) (run 47685139192, results/2026-12-06-x86-windows-paket.json)
- Karar: D-041; 06b → 06b/06c bölündü
- Açık: AppContainer profili ve ACL girdileri eklenti kaldırılınca kalıyor (06c)

### faz-3/06c-windows-kendini-guncelleme — tamam (79de9a9)
- Ne var: serveslotd handoff.rs (`launch`, `current_bin`, `is_child`, `watch_stop_event`, `HANDOFF_EXIT`=75, kill-on-close Job); lib.rs Windows başlatıcı dalı, `exec_self` çocukta 75 ile çıkar, `test_fail_hook` (SERVESLOT_TEST_FAIL_VERSION); selfupdate `bin_name()`, `running()`; winservice `file_logger`; prune Windows'ta çalışan sürüm klasörünü atlar
- Sonraki adımın kullanacağı: servis denetimi `scripts/windows_service_check.py` (17 denetim); bench Windows'ta hâlâ derlenmiyor (42 hata, 07)
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: servis denetimleri 17/17 (v1 slottan, v2 SCM yeniden başlatmadan devralır, ilk başlangıçta düşen v3 v2'ye geri alınır, sc stop başlatıcı+çalışma zamanı+eklentileri bitirir) (run 47687918236, results/2026-12-06-x86-windows-guncelleme.json); güncellemede eklenti boşluğu ölçülmedi
- Karar: D-042; ACL/profil temizliği 07'ye taşındı
- Açık: SERVESLOT_TEST_FAIL_VERSION ürün kodunda test kancası; konsolda Ctrl+C hâlâ sınanmadı

### faz-3/07a-windows-ipc-kiyas — tamam (6d313bb)
- Ne var: serveslot-bench Windows'ta: sys/win.rs (QPC saat, GetProcessTimes, adlandırılmış boru, kill-on-close Job `bind_child`, `set_socket_buffers`), afunix.rs (Winsock AF_UNIX), paths.rs `Setup.addr`/`Listener`/`Producer::connect`/`Consumer::listening`, olaylı halkalar; grpc.rs `start_tcp`/`connect_tcp`; CI adımı "IPC comparison"
- Sonraki adımın kullanacağı: fanout/pipeline/plugin/wasm `#[cfg(unix)]`; wasmtime/extism yalnız Unix bağımlılığı; Windows yolu adresli (`Path::addressed`)
- Çalıştır: Actions "windows" (adım "IPC comparison")
- Ölçüm: EPYC 7763 4 vCPU Server 2025: kayıpsız konu 1 MiB 41482 MB/s / AF_UNIX 7368 (5,6×), 4 MiB 17297 / 8240 (2,1×), 64 KiB 1,7×; CPU/GB 34 %–4× az; gRPC'ye 19–47× (run 47691435223, results/2026-12-06-x86-win-ipc{,-buf}.json)
- Karar: D-043; 07 → 07a/07b bölündü
- Açık: 1 kopyalı halka 4 MiB'de AF_UNIX düzeyinde (7856/8240); servis denetiminde v3 geri alma beklemesi 30→60 s (SCM zinciri uzun sürdü, geri alma doğru)

### faz-3/07b-windows-dagitim-wasm — tamam (8c30c17)
- Ne var: fanout.rs Windows'ta (AF_UNIX, TCP üzerinden gRPC, olaylı halka; `ring_setup`/`lossless_setup`/`publisher`/`subscriber`), yeni `ring-lossless` dağıtım yolu (K imleç, üretici `joins` ≥ K bekler; tüm platformlar); wasm komutu Windows'ta (süreç satırı `serveslot-process-lossless`); CI adımı "Fan-out and Wasm"
- Sonraki adımın kullanacağı: pipeline/plugin hâlâ `#[cfg(unix)]` (main.rs `other_cmd`); 07a Setup/Listener düzeni
- Çalıştır: Actions "windows"
- Ölçüm: dağıtım 1 MB K=4: kayıpsız konu 34214 MB/s / AF_UNIX 9900 (3,5×, CPU/GB %27), gRPC 2256 (run 47698831699, EPYC 9V74); Wasm: target-cpu=native wasmtime'dan 1,8–4,4× hızlı, taban derleme denk (run 47702022004, EPYC 9V45) (results/2026-12-06-x86-win-{dagitim,dagitim-buf,wasm}.json)
- Karar: D-044; 07b → 07b/07c bölündü
- Açık: servis denetimi v3 geri alma: ilk "runtime 2" pid'i sorguda ölü çıkıyor (geri alma doğru); denetim artık canlı v2 bekler ve tüm v2 başlangıçlarını kaydeder (`rt_v2_starts_after_v3`) — kısa ömürlü v2'nin nedeni 07c'de incelenecek; dağıtımda K=2 düşüşü açıklanmadı

### faz-3/08-faz3-kapisi — yarım (kod tamam; kullanıcı kararı bekleniyor)
- Ne var: scripts/gate_faz3.py (gate_faz2 ölçütleri Windows'ta); doc_check.py `os=unix|windows` işareti, Windows'ta Git Bash; windows.yml `gate` işi (girdi gate=true)
- Sonraki adımın kullanacağı: kapı JSON'ları results/2026-12-07-x86-gate-faz3-{a,b}.json
- Çalıştır: Actions "windows" gate=true
- Ölçüm: koşu a Xeon 8573C 8/9 (belge bloğu, düzeltildi); koşu b EPYC 9V74 8/9: 64 KiB'de en iyi halka 6268 MB/s / AF_UNIX 10427 (0,6×), 1–4 MiB 2,2–5,9×; Linux gate_faz1 9/9, macOS gate_faz2 9/9
- Açık: 64 KiB'de Windows'ta makineye bağlı düşüş (bizim yol 17377→6268 MB/s), nedeni bilinmiyor
- Karar: kullanıcı "önce 64 KiB'yi çöz" (D-046, adım 08a); lisans çift: AGPL + ticari (D-047)
- Kalan: 08a sonrası kapı yeniden; faz kapanışı

### faz-3/07d-windows-acl-uyandirma — tamam (1cae8a7)
- Ne var: `serveslotd uninstall` + install `mark_removed`/`delete_removed`; `Supervisor::remove` (Windows: `sandbox::forget` profili ve SID ACE'lerini siler, `container_sid`); `serveslot-bench idle`; scripts/docker_probe.py; CI girdisi `quick`
- Sonraki adımın kullanacağı: Windows ölçümlerinin tamamı results/2026-12-0{6,7}-x86-win-*.json; servis denetimi 17/17
- Çalıştır: Actions "windows" (quick=true kısa koşu)
- Ölçüm: boşta abone EPYC 7763: halka 1,57 M çevrim/s, kayıpsız 1,79 M (<%0,1 çekirdek), uyandırma 46–53 µs (run 47762272494, results/2026-12-07-x86-win-uyandirma.json); Docker: koşucuda yalnız Windows konteyneri, Linux ölçülemedi (results/2026-12-07-x86-win-docker.json)
- Karar: D-045 (kaldırma işareti)
- Açık: "ikinci v2" aslında geri alan v3 sürecinin yanıltıcı log satırıydı; artık "handing over" yazar, denetim tek v2 ister

### faz-3/07c-windows-medya — tamam (1eea92c)
- Ne var: paths `Setup::consumer`/`Setup::child_args`/`paths::producer` (adresli ve handle'lı yollar tek yerden); pipeline/plugin Windows'ta (varsayılan yollar AF_UNIX, adlandırılmış boru, halkalar, gRPC); tests/media_plugins.rs Windows'ta; scripts/media_serveslotd.py Windows'ta (Get-Process CPU, Win32_Process); CI adımı "Media pipeline"
- Sonraki adımın kullanacağı: bench'in tamamı Windows'ta; servis denetiminde `rt_v2_starts_after_v3` = iki v2 başlangıcı (3464, 3596)
- Çalıştır: Actions "windows"
- Ölçüm: EPYC 9V45 4 vCPU Server 2025, 1080p, 30 fps: serveslotd eklentileri 1,61 ms CPU/kare, p50 1,77 ms; AF_UNIX 3,33 ms, 2,89 ms; gRPC akış 12,5 ms, 7,74 ms; azami 636 / 569 fps (run 47745316275, results/2026-12-07-x86-win-medya{,-serveslotd,-buf}.json)
- Karar: 07c → 07c/07d bölündü
- Açık: Windows CPU zamanı 15,6 ms adımlı (sütun kaba); azami hızda kayıpsız satırlar kuyrukta bekler (p50 24 ms)

## Faz 3 tablosu (kapandı 2026-12-07)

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
| [07c-windows-medya](steps/faz-3/07c-windows-medya.md) | tamam | 1eea92c |
| [07d-windows-acl-uyandirma](steps/faz-3/07d-windows-acl-uyandirma.md) | tamam | 1cae8a7 |
| [08-faz3-kapisi](steps/faz-3/08-faz3-kapisi.md) | tamam | 7183f3e |
| [08a-windows-64k](steps/faz-3/08a-windows-64k.md) | tamam | c6ca2e9 |
