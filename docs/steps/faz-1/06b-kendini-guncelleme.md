# 06b — serveslotd'nin kendini paketle güncellemesi

**Amaç:** Çalışma zamanının imzalı paketle güncellenmesi, çökerse önceki sürüme dönmesi.

**Önkoşul:** yok (D-023: çekirdek bu repoda; selfupdate'teki çalışma zamanı adı artık `serveslotd`).

**Oku:** crates/serveslot-core/src/selfupdate.rs, docs/PACKAGE.md "Updating the runtime".

**Yapılacaklar**
- `serveslotd run ... --runtime-root <dir>`; packaging/serveslotd.service'in `current` bağlantısından başlatılan biçimi.
- systemd_check'e: yeni çalışma zamanı sürümü kurulup exec ediliyor; çöken sürüm geri alınıyor.

**Bitti sayılır:** Test yeşil; eklenti kesinti süresi ölçülmüş (results/).

**Kapsam dışı:** Paket deposu.
