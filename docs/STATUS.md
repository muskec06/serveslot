# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-3/02d Windows serveslotd ve gömülü kip.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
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
| [02d-windows-serveslotd](steps/faz-3/02d-windows-serveslotd.md) | bekliyor | |
| [03-windows-uyandirma](steps/faz-3/03-windows-uyandirma.md) | bekliyor | |
| [04-windows-sandbox](steps/faz-3/04-windows-sandbox.md) | bekliyor | |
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

### faz-3/02c-windows-cekirdek-surec — tamam (11e356c)
- Ne var: platform/unix_group.rs ve platform/windows/{child,limits,sandbox}.rs (`Group`: pid, `terminate`/`kill`/`reap`/`reap_blocking`; Windows `spawn(Spawn)` askıda CreateProcessW + handle listesi + Job); supervisor `Launch` + `launch_plugin` (Unix/Windows); osutil.rs; control `serve` kapanışta `forget_peer`; manifest yol denetimi `Path::is_absolute`
- Sonraki adımın kullanacağı: `crate::platform::Group`, `platform::child::spawn`; Windows sanal alan/sınır yer tutucuları (`Support::missing` = "AppContainer (faz-3/04)")
- Çalıştır: Actions "windows" (`cargo test -p serveslot-core --lib --test bus`)
- Ölçüm: Windows Server 2025: core lib 38/38, bus 2/2 (çöken abone yalnız kendisi yeniden başladı) (run 47648581365, results/2026-12-06-x86-windows-cekirdek.json)
- Karar: D-035 (Job nesnesi = eklenti grubu); 02c → 02c çekirdek / 02d serveslotd+gömülü
- Açık: aracılı TCP Windows'ta yok (WSADuplicateSocketW); yumuşak durdurma yok; Windows'ta symlink yetki ister (06)

### faz-3/02b-windows-sdk — tamam (51623c0)
- Ne var: sdk map.rs (`map`/`unmap` mmap|MapViewOfFile, `inherited_fd(i64)` fd|handle), sys.rs (`write`/`read`/`packet_call`), client/ring/devices `serveslot_proto::os`; proto `platform::packet_pair` (Windows mesaj kipli boru); Windows'ta `Client::connect` Unsupported
- Sonraki adımın kullanacağı: 02c sahte cihaz kanalı için Windows'ta `platform::packet_pair`; eklentiye `SERVESLOT_CONTROL_FD`=handle değeri (onluk)
- Çalıştır: Actions "windows" (`cargo test -p serveslot-proto -p serveslot-sdk`)
- Ölçüm: Windows Server 2025: proto 10/10, sdk 12/12 + doctest (run 47646110402); Linux A/B (Xeon VM) fanout K=4 ve medya hattı ±%5 içinde (en büyük −3.8 %; results/2026-12-06-x86-ab-windows-sdk.json)
- Karar: —
- Açık: aracılı TCP (`connect`) Windows'ta WSADuplicateSocketW ister (02c)

### faz-3/02a-windows-kontrol-kanali-handle — tamam (9c7e66d)
- Ne var: proto/src/os.rs (`OwnedFd`/`BorrowedFd`/`AsFd` Unix'te std, Windows'ta handle); proto/platform/windows.rs (`control_pair` adlandırılmış boru + istemci pid denetimi, `shared_memory(_ro)` bölüm + FILE_MAP_READ, `set_peer`/`forget_peer`/`duplicate_for`/`received_handle`, `wait` geçici yoklama); wire.rs Windows çerçevesi (mesaj + u8 sayı + u64 handle'lar)
- Sonraki adımın kullanacağı: `serveslot_proto::os::*` (sdk/core `std::os::fd` yerine); 02c her eklenti kanalı için `platform::set_peer(sock, süreç)` ve kapanışta `forget_peer`
- Çalıştır: Actions "windows" (`cargo test -p serveslot-proto`); yerelde `cargo clippy --target x86_64-pc-windows-msvc -p serveslot-proto --all-targets`
- Ölçüm: Windows Server 2025: proto 9/9 (çocuk süreç salt-okur bölümü alıp okudu, yazılabilir eşleyemedi) (run 47641467907)
- Karar: 02a → 02a proto / 02b SDK / 02c çekirdek; çerçeve D-034'te
- Açık: eşzamanlı okuma+yazma aynı boru ucunda Windows'ta sıralanır (eşzamanlı G/Ç yok); bugün kanal istek/yanıt, sorun değil
