# 06b — serveslotd'nin kendini paketle güncellemesi

**Amaç:** Çalışma zamanının imzalı paketle güncellenmesi, çökerse önceki sürüme dönmesi.

**Önkoşul:** Edgeslot isteği E-5 (docs/plans/edgeslot-istekleri.md): `selfupdate` çalışma zamanı adı
ve `--version` öneki sabit `edgeslotd`; çekirdekte parametre olmalı (D-003). O gelene kadar ertelendi (D-015).

**Oku:** Edgeslot crates/edgeslotd/src/selfupdate.rs, docs/PACKAGE.md "Updating the runtime".

**Yapılacaklar**
- `serveslotd run ... --runtime-root <dir>`; packaging/serveslotd.service'in `current` bağlantısından başlatılan biçimi.
- systemd_check'e: yeni çalışma zamanı sürümü kurulup exec ediliyor; çöken sürüm geri alınıyor.

**Bitti sayılır:** Test yeşil; eklenti kesinti süresi ölçülmüş (results/).

**Kapsam dışı:** Paket deposu.
