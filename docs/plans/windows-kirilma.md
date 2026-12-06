# Windows'ta kırılan yerler ve tasarım notu (faz-3/01 çıktısı, adım 02–06'nın girdisi)

Kaynak: GitHub Actions windows-2025 koşusu (results/2026-12-06-x86-windows-ortam.json: Windows Server 2025
10.0.26100, 4 vCPU AMD, rustc 1.100.1) ve yerelde `cargo check --target x86_64-pc-windows-msvc`. Her crate
proto'nun açık hatasında durur ("this operating system is not supported yet"; CLAUDE.md kuralı çalışıyor), hata
zincirlemeli olduğundan envanter derleme hatası + kaynak taramasıdır.

| Crate / modül | Unix'e özgü | Windows karşılığı | Adım |
| --- | --- | --- | --- |
| proto/platform, wire.rs | AF_UNIX socketpair, `sendmsg`/`recvmsg` + SCM_RIGHTS, `OwnedFd` | çift yönlü adlandırılmış boru (çalışma zamanı iki ucu da açar, istemci ucu eklentiye miras); fd yerine handle değeri mesajda (aşağıda) | 02a |
| proto/platform `shared_memory(_ro)` | memfd/shm + mühür, salt-okur fd | adsız bölüm `CreateFileMappingW`; abone için yalnız `FILE_MAP_READ` haklı çoğaltılmış handle (yazma eşlemesi imkânsız) | 02a |
| proto/platform `wait`/`wake_all`, layout.rs | futex / `__ulock_*` | `WaitOnAddress` yalnız süreç içi → konu başına olay nesnesi (handle olarak geçer) + bekleyen sayacı | 03 |
| sdk/ring.rs, map.rs, client.rs (7+5+7 fd kullanımı) | `mmap`, `OwnedFd`, `SERVESLOT_CONTROL_FD` | `MapViewOfFile`; `OwnedHandle`; ortamda handle değeri | 02a |
| sdk/devices.rs, core/devices.rs (21) | ioctl, termios, gpio cdev | seri port COM handle'ı (`CreateFileW`); gpio Windows'ta desteklenmez (Unsupported) | 02b/04 |
| core/control.rs `Connect` | açılmış soket fd'si geçirilir | `WSADuplicateSocketW` (hedef pid ile) — DuplicateHandle soketlerde önerilmez (Winsock tanımayabilir) | 02b |
| core/bus.rs (8) | memfd, `/proc/self/fd` | bölüm handle'ları tutulan listede | 02a |
| core/supervisor.rs, platform/child | fork/exec, setsid, rlimit, setuid, sinyal, waitpid | `CreateProcessW` + `PROC_THREAD_ATTRIBUTE_HANDLE_LIST` (yalnız verilen handle miras), `TerminateProcess`, süreç handle'ında bekleme | 02b |
| core/platform/sandbox | Landlock/seccomp, Seatbelt | AppContainer (yol ACL'leri, `internetClient` yeteneği), düşük bütünlük; geri dönüş kısıtlı token | 04 |
| core/platform/limits, yetim eklenti | cgroup, footprint denetimi, `stop_leftover` | Job nesnesi: bellek ve CPU oranı, `KILL_ON_JOB_CLOSE` (yetim kalmaz) | 05 |
| core/selfupdate.rs | `execve` aynı pid | çalışan exe kilitli → yeni süreç + devir (eklenti handle'ları yeniden verilir) | 06 |
| serveslotd systemd.rs, launchd.rs | sd_notify, journald, syslog | SCM servisi, Olay Günlüğü (ReportEvent) | 06 |
| C/Python SDK | futex/ulock, SCM_RIGHTS, mmap | kernel32: ReadFile/WriteFile, MapViewOfFile, WaitForSingleObject | 05b |
| serveslot-bench, -stage | UnixStream, pipe, PDEATHSIG | AF_UNIX (Windows 10 1803+, akış), adlandırılmış boru; job ile ebeveyn ölümü | 07 |

## Tasarım notu: yetki = handle

- Bugün eklenti yalnız **alır** (çalışma zamanı → eklenti; core/control.rs). Bu yön Windows'ta kolay: çalışma
  zamanı eklentinin süreç handle'ını tutar, nesneyi `DuplicateHandle` ile doğrudan eklenti sürecine çoğaltır ve
  mesajda yalnız handle değerini yollar. Eklenti değeri `OwnedHandle` yapar. Çoğaltılan handle'ın erişim hakları
  çalışma zamanınca seçilir (abone: `FILE_MAP_READ`), nesnenin ACL'si yeniden denetlenmez → AppContainer içindeki
  eklenti de kullanır. "Yetki = tanımlayıcı" modeli korunur.
- Mesaj biçimi aynı kalır; fd listesinin yerine mesajın sonuna handle değerleri (u64) eklenir. Çerçeve macOS'taki
  gibi akışta 4 bayt uzunluk. Unix tarafında protokol değişmez.
- Kontrol kanalı: Windows'ta `socketpair` ve fd geçişi yok; AF_UNIX handle taşımaz ve std'de yok. Seçim: rastgele
  adlı, `FILE_FLAG_FIRST_PIPE_INSTANCE` ve `PIPE_REJECT_REMOTE_CLIENTS` ile açılan çift yönlü bayt kipli boru;
  istemci ucu `SERVESLOT_CONTROL_FD` ile aynı adlı ortam değişkeninde handle değeri olarak verilir (C/Python
  ReadFile/WriteFile ile kullanır).
- Uyandırma: `WaitOnAddress` belgelere göre yalnız aynı süreçteki iş parçacıkları içindir. Konu başına olay
  nesnesi + paylaşımlı bellekte bekleyen sayacı (yayıncı yalnız bekleyen varsa `SetEvent`) adım 03'te ölçülür.
- Bağımlılık: Win32 çağrıları için `windows-sys` (Microsoft, MIT/Apache-2.0, yalnız `cfg(windows)`); std ve
  rustix bunları sunmuyor (D-034).

Sonuç: en büyük kalemler kontrol kanalı + handle geçişi (02a), süreç başlatma (02b) ve AppContainer (04). Job
nesnesi Linux/macOS'tan daha güçlü bir yetim önleme verir. Linux ve macOS davranışı değişmeden kalmalı.
