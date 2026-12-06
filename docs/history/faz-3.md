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
