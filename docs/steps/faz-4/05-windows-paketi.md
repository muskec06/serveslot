# 05 — Windows paketi

**Amaç:** x86_64 için zip ve kurulum betiği (servis kaydı, klasörler, ACL), isteğe göre MSI.

**Önkoşul:** 04.

**Oku:** docs/SERVER.md "Windows (service)", scripts/windows_service_check.py.

**Yapılacaklar**
- `scripts/package_windows.ps1`: zip + `install.ps1`/`uninstall.ps1` (sc.exe kaydı, failure eylemleri, ProgramData klasörleri); MSI yalnız ücretsiz araçla (WiX) ve CI'da kurulabiliyorsa.
- windows-2025 CI'da kur → servis altında örnek eklenti → kaldır (profil/ACL izi yok, 07d testi gibi).

**Bitti sayılır:** CI'da kur/çalıştır/kaldır yeşil; results/<tarih>-windows-paket.json.

**Kapsam dışı:** Authenticode kod imzası sertifikası (ücretli: kullanıcı kararı).
