# 06b — Windows: imzalı paket, geri alma, kendini güncelleme

**Amaç:** Windows'ta imzalı paket kurulumu ve geri alma (slot `current` bağı); çalışma zamanı güncellemesi.

**Önkoşul:** 06a.

**Oku:** crates/serveslotd/src/package.rs; crates/serveslot-core/src/selfupdate.rs; scripts/launchd_check.py (paket ve runtime bölümleri); scripts/windows_service_check.py.

**Yapılacaklar**
- `current` symlink'i Windows'ta yetki ister → dizin bağlantısı (junction) ya da `current` dosyası; package ve runtime_update testleri Windows'ta.
- Kendini güncelleme: çalışan exe kilitli → execve yerine yeni süreç + devir (servis altında SCM'ye çıkış kodu ile yeniden başlatma ya da çocuk süreç); yuva düzeni aynı.
- ACL temizliği: kaldırılan eklentinin AppContainer profili ve ACL girdileri.
- windows_service_check.py'ye paket ve runtime denetimleri.

**Bitti sayılır:** paket + runtime denetimleri Windows CI'da yeşil; package/runtime_update testleri Windows'ta.

**Kapsam dışı:** Kıyas.
