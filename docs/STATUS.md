# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-3/05 Windows sınırlar (Job nesnesi).
**Rapor sayacı:** 3/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-06 faz-3 ara](reports/2026-12-06-faz-3-ara.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 12 | aktif |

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
| [05-windows-sinirlar](steps/faz-3/05-windows-sinirlar.md) | bekliyor | |
| [05b-windows-c-python-sdk](steps/faz-3/05b-windows-c-python-sdk.md) | bekliyor | |
| [06-windows-servis-paket](steps/faz-3/06-windows-servis-paket.md) | bekliyor | |
| [07-windows-kiyas](steps/faz-3/07-windows-kiyas.md) | bekliyor | |
| [08-faz3-kapisi](steps/faz-3/08-faz3-kapisi.md) | bekliyor | |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans AGPL-3.0-only (D-026); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)

## Devir notları (son 3)

### faz-3/04-windows-sandbox — tamam (9367db6)
- Ne var: platform/windows/sandbox.rs (`probe` tek sefer, `profile` kilitli, `grant`/`grant_if_allowed` ACL, `Container{sid, capabilities}`, `profile_name`); child.rs öznitelik listesine `SECURITY_CAPABILITIES`, AppContainer'da `LOCALAPPDATA`; tüm platformlarda `Rules.name` = "<eklenti>:<çalışma klasörü>"; testee Windows ağ/süreç yoklaması
- Sonraki adımın kullanacağı: Job nesnesi `child::spawn` içinde (05'te sınırlar oraya); eklentiler artık varsayılan olarak AppContainer'da
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: sandbox 4/4 (izinsiz dosya err5, izinsiz TCP err10013, izinsiz UDP yanıtsız), bus/devices/smoke/embedded/large AppContainer'da yeşil (run 47662467083, results/2026-12-06-x86-windows-sandbox.json); başlatma maliyeti ölçülmedi (test süresi large 2.6→4.4 s)
- Karar: D-037
- Açık: ACL girdileri yollarda kalır (eklenti kaldırılınca temizlik 06); sistem çağrısı süzgeci yok; ağ testi 1.1.1.1'e bağlı (internetsiz makinede online kısmı düşer)

### faz-3/03-windows-uyandirma — tamam (7a53402)
- Ne var: proto windows.rs (`event`, `set_event`, `register_waker`/`unregister_waker`, olaylı `wait`/`wake_all`, kayıtsızsa `poll`); sdk ring `Publisher/Subscriber::from_handles(ring, signal, Events, info)`, `Shared` Drop'ta kaydı siler; core bus `Topic::event_fds`, Granted Windows'ta 4 handle; stage soket kipi `mod sock` (Windows'ta Unsupported)
- Sonraki adımın kullanacağı: olaylar adsız handle (AppContainer'a DuplicateHandle ile geçer); bench'in kendi belleği kayıtsız → yoklar (07'de olay eklenmeli)
- Çalıştır: Actions "windows" (`cargo test --no-fail-fast -p serveslot-core -p serveslotd -p serveslot -p serveslot-stage`)
- Ölçüm: Windows Server 2025: large 2/2 (4 MiB kayıt; kayıpsız 1 MiB 300 kayıt, lost 0), proto 11/11, bus/smoke/embedded yeşil (run 47652713761, results/2026-12-06-x86-windows-uyandirma.json); gecikme/CPU ölçülmedi (07)
- Karar: D-036
- Açık: 2 ms dilim boşta bekleyen başına ~500 uyanma/s → 07'de CPU ölçülecek; stage soket kipi Windows AF_UNIX ile 07'de

### faz-3/02d-windows-serveslotd — tamam (46a0b88)
- Ne var: serveslotd service_none.rs (Windows'ta systemd/syslog kancaları boş), `exec_self` Windows'ta açık hata, `DEFAULT_STATE_DIR` C:\ProgramData\Serveslot\state; serveslot `serveslot_proto::os`; demo-frames `EXE_SUFFIX`; testlerde `taskkill`/`tasklist` yardımcıları
- Sonraki adımın kullanacağı: Windows CI adımı `cargo test --no-fail-fast -p serveslot-core -p serveslotd -p serveslot`; Unix'e bağlı test dosyaları `#![cfg(unix)]` + hangi adımda açılacağı yorumu
- Çalıştır: Actions "windows"
- Ölçüm: Windows Server 2025: smoke 3/3 (taskkill edilen kaynak yalnız kendisi yeniden başladı), embedded 3/3, devices 3/3, bus 2/2, core 38/38 (run 47651204307, results/2026-12-06-x86-windows-serveslotd.json)
- Karar: —
- Açık: Ctrl+C ile kapanış (signal-hook SIGINT) Windows'ta sınanmadı → 06 servis; sandbox/limits/sdks/package testleri 04/05/05b/06'da açılacak
