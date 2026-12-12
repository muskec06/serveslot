# 06e — Kurulum ve daemon: inceleme bulguları (P3, P6–P9)

**Amaç:** 06b'nin kurulum/daemon bulgularından tasarım kararı gerektirmeyenler (P3, P6, P7, P8, P9) kapanır.
P4, P5 ve X6 06f'ye ayrıldı (bir oturuma sığmadı; P4 tasarım kararı ister).

**Önkoşul:** 06b.

**Oku:** crates/serveslot-core/src/{install,package,manifest,osutil}.rs, crates/serveslotd/src/{lib,status,package}.rs.

**Yapılacaklar**
- P3: kurulumda `validate` + kurulu kümeyle `validate_set`; başlangıçta bozuk slot atlanır, diğerleri çalışır (`manifest::usable`).
- P6: her üye yazılmadan önce imzalı özetle karşılaştırılır.
- P7: slot değişikliklerinde (kurulum, geri alma, silme, kurtarma) slot başına kilit.
- P8: geçici dosyalar rastgele ad + create_new + rename (`osutil::create_temp_beside`, `write_replace`).
- P9: durum istemcisine toplam 1 sn, tur başına en fazla 8 istemci.

**Bitti sayılır:** Her bulgu testli düzeltildi; SECURITY.md ve THREAT_MODEL (B7–B9) güncel.

**Kapsam dışı:** P4, P5, X6 (06f); ücretli dış denetim.
