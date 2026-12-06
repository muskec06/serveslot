# 06c — Windows: çalışma zamanının kendini güncellemesi ve ACL temizliği

**Amaç:** Windows'ta çalışma zamanı güncellemesi (yeni sürüm, deneme, geri alma) ve kaldırılan eklentinin AppContainer/ACL temizliği.

**Önkoşul:** 06b.

**Oku:** crates/serveslotd/src/package.rs; crates/serveslot-core/src/selfupdate.rs; scripts/launchd_check.py (paket ve runtime bölümleri); scripts/windows_service_check.py.

**Yapılacaklar**
- runtime_update testi Windows'ta (işaretçiler dosya, D-041).
- Kendini güncelleme: çalışan exe kilitli → execve yerine yeni süreç + devir (servis altında SCM'ye çıkış kodu ile yeniden başlatma ya da çocuk süreç); yuva düzeni aynı.
- ACL temizliği: kaldırılan eklentinin AppContainer profili ve ACL girdileri.
- windows_service_check.py'ye runtime denetimleri.

**Bitti sayılır:** runtime denetimleri Windows CI'da yeşil; runtime_update testi Windows'ta.

**Kapsam dışı:** Kıyas.
