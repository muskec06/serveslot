# 04 — Windows: sanal alan

**Amaç:** Manifestteki `[needs]` Windows'ta uygulanır: AppContainer (dosya erişimi yalnız verilen yollara ACL ile), ağ yetkisi `internetClient` yeteneğiyle; desteklenmezse `strict` eklenti başlamaz.

**Önkoşul:** 02c.

**Oku:** crates/serveslot-core/src/platform/macos/sandbox.rs (`Support`, `Prepared`); tests/sandbox.rs.

**Yapılacaklar**
- AppContainer profili (eklenti başına), okuma/yazma yollarına ACL, düşük bütünlük seviyesi; geri dönüş: kısıtlı token.
- `Support` alanları (files, net, syscalls=false), uyarılar, json alanları.
- tests/sandbox.rs Windows'ta `must_enforce` (izin verilmeyen dosya ve ağ reddedilir).

**Bitti sayılır:** sandbox testi Windows CI'da yeşil; yöntem DECISIONS'a.

**Kapsam dışı:** Sınırlar (05).
