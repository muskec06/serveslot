# 06 — İmzalı paket ve otomatik geri alma (sunucu)

**Amaç:** Edgeslot'un paket/kurulum/geri alma yeteneğini serveslotd'de kullanılabilir kılmak.

**Oku:** Edgeslot docs/PACKAGE.md, crates/edgeslotd/src/{package,install,sign,selfupdate}.rs.

**Yapılacaklar**
- serveslotd: `keygen/pack/inspect/install` alt komutları (çekirdeğe ince sarmalayıcı), `--runtime-root` ile kendini güncelleme.
- systemd altında: kötü eklenti sürümü kurulunca otomatik geri dönüş testi (systemd_check'e ek).

**Bitti sayılır:** İmzalı paket kurulup çalışıyor; bozuk sürüm geri alınıyor; test yeşil.

**Kapsam dışı:** Paket deposu/dağıtım sunucusu.
