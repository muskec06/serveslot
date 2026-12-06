# 06c — Windows: çalışma zamanının kendini güncellemesi ve ACL temizliği

**Amaç:** Windows'ta çalışma zamanı güncellemesi (yeni sürüm, deneme, geri alma).

**Önkoşul:** 06b.

**Oku:** crates/serveslotd/src/package.rs; crates/serveslot-core/src/selfupdate.rs; scripts/launchd_check.py (paket ve runtime bölümleri); scripts/windows_service_check.py.

**Yapılacaklar**
- Unix runtime_update testi (aynı pid, /bin/sh sarmalayıcı) yerine Windows'ta gerçek SCM altında servis denetimi.
- Kendini güncelleme: çalışan exe kilitli → execve yerine yeni süreç + devir (servis altında SCM'ye çıkış kodu ile yeniden başlatma ya da çocuk süreç); yuva düzeni aynı.
- windows_service_check.py'ye runtime denetimleri.

**Bitti sayılır:** runtime denetimleri Windows CI'da yeşil.

**Kapsam dışı:** Kıyas; ACL/AppContainer profili temizliği (07'ye taşındı).
