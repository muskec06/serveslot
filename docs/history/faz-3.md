# Faz 3 devir notları (arşiv)

### faz-3/01-windows-ortam — tamam (3d34fd9)
- Ne var: .github/workflows/windows.yml (windows-2025, ci_build.py ile crate başına derleme, makine bilgisi); docs/plans/windows-kirilma.md (envanter + yetki=handle tasarımı)
- Sonraki adımın kullanacağı: windows.yml (testler buraya eklenir); yerelde `cargo check --target x86_64-pc-windows-msvc -p <crate>`
- Çalıştır: `gh api -X POST repos/muskec06/serveslot/actions/workflows/windows.yml/dispatches -f ref=<dal>`
- Ölçüm: Windows Server 2025 (10.0.26100, 4 vCPU AMD): 7/7 crate proto'nun açık "desteklenmiyor" hatasında duruyor (results/2026-12-06-x86-windows-ortam.json)
- Karar: D-034 (handle çoğaltma, adlandırılmış boru kontrol kanalı, windows-sys)
- Açık: soket aracılığı (`Connect`) WSADuplicateSocketW ister; gpio Windows'ta yok
