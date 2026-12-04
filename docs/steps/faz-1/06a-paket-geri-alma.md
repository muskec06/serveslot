# 06a — İmzalı paket ve eklenti geri alma (sunucu)

**Amaç:** Edgeslot'un paket/kurulum/geri alma yeteneğini serveslotd'de kullanılabilir kılmak.

**Oku:** Edgeslot docs/PACKAGE.md, crates/edgeslotd/src/{package,install,sign}.rs.

**Yapılacaklar**
- serveslotd: `keygen/pack/inspect/unpack/install` alt komutları (çekirdeğe ince sarmalayıcı; varsayılanlar /var/lib/serveslot/slots, /etc/serveslot/trusted).
- systemd altında: kötü eklenti sürümü kurulunca otomatik geri dönüş testi (systemd_check'e ek).

**Bitti sayılır:** İmzalı paket kurulup çalışıyor; bozuk sürüm geri alınıyor; test yeşil.

**Kapsam dışı:** serveslotd'nin kendini güncellemesi (06b); paket deposu/dağıtım sunucusu.
