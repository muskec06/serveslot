# 03 — Linux paketleri (deb, rpm, tar.gz)

**Amaç:** x86_64 ve aarch64 için kurulabilir paketler: serveslotd + systemd birimi + varsayılan klasörler + C/Python SDK.

**Önkoşul:** 02.

**Oku:** packaging/serveslotd.service, docs/SERVER.md "Install".

**Yapılacaklar**
- `scripts/package_linux.sh`: tar.gz (her mimari), deb ve rpm (ek ücretli araç yok); kurulumda `serveslot` sistem kullanıcısı, /var/lib/serveslot, /etc/serveslot/trusted.
- Paketlerin içeriği ve boyutu ölçülür; temiz konteynerde (Debian, Fedora) kur → örnek eklenti çalıştır → kaldır.
- Paket imzası: Serveslot'un kendi imzası (minisign tarzı mevcut `sign` modülü) ile SHA256SUMS imzalanır.

**Bitti sayılır:** CI'da Debian ve Fedora konteynerinde kur/çalıştır/kaldır yeşil; results/<tarih>-linux-paket.json.

**Kapsam dışı:** Paket deposu (apt/yum repo) barındırma (dış hizmet: kullanıcıya sorulur).
