# 03b — Gömülü kip: dayanıklılık

**Amaç:** Gömülü `Host` uzun koşuda sızıntısız: uygulama yayıncı, eklentiler abone; öldürme ve paket kur/kaldır döngüsü altında bellek, fd ve süreç sayısı sabit.

**Önkoşul:** 03a.

**Oku:** scripts/soak.py, crates/serveslot/src/lib.rs (`install`, `remove`, `status`), docs/EMBEDDING.md.

**Yapılacaklar**
- soak.py'nin gömülü kipi (veya ayrı bir gömülü dayanıklılık programı): uygulama yayıncı, eklentiler abone; eklenti öldürme + paket kur/kaldır döngüsü; RSS, fd, süreç sayısı izlenir.
- 30 dk CI'da iki mimaride; sonuç results/ altında.

**Bitti sayılır:** gömülü dayanıklılık ölçütleri yeşil (RSS ve fd artışı sınır altında, artık süreç yok).

**Kapsam dışı:** GUI örnek uygulama (04).
