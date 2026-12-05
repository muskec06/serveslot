# 06b — launchd altında paket ve kendini güncelleme

**Amaç:** İmzalı paket kurma/geri alma ve çalışma zamanının kendini güncellemesi (D-025) launchd altında.

**Önkoşul:** 06a.

**Oku:** scripts/launchd_check.py; scripts/systemd_check.py (`packages`, `runtime_packages`); packaging/serveslotd-runtime.conf.

**Yapılacaklar**
- launchd_check.py'ye systemd_check'teki paket denetimleri: imzalı v1 kurulur ve çalışır, çöken v2 geri alınır, imzasız paket reddedilir.
- Çalışma zamanı güncellemesi: `--runtime-root` ile plist eki; v2 aynı pid ile exec, çöken v3 geri alınır; eklenti boşluğu ölçülür.

**Bitti sayılır:** launchd_check.py paket + runtime denetimleriyle macOS CI'da yeşil; results/.

**Kapsam dışı:** Paket deposu, notarization.
