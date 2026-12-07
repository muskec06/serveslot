# 03a — Linux paketleri: tar.gz ve deb (x86_64)

**Amaç:** x86_64 için kurulabilir tar.gz ve deb: serveslotd + systemd birimi + gömme kütüphanesi + C/Python SDK; temiz Debian/Ubuntu'da kur → eklenti çalıştır → kaldır.

**Önkoşul:** 02.

**Oku:** packaging/serveslotd.service, docs/SERVER.md "Install".

**Yapılacaklar**
- `scripts/package_linux.sh`: tar.gz ve deb (yalnız dpkg-deb), postinst/prerm/postrm; derleme debian:12'de (glibc 2.36).
- `scripts/linux_package_check.sh`: kur, sürüm, klasörler, birim, kütüphane, `serveslotd check`, eklenti çalışır, SIGTERM sonrası iz yok, kaldır, purge.
- CI (linux.yml): `package` (debian:12) ve `package-check` (debian:12, debian:13, ubuntu:24.04).

**Bitti sayılır:** CI'da üç konteynerde kur/çalıştır/kaldır yeşil; results/<tarih>-linux-paket.json.

**Kapsam dışı:** rpm, aarch64, imza (03b); paket deposu.
