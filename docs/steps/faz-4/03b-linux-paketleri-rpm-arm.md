# 03b — Linux paketleri: rpm, aarch64, imzalı özetler

**Amaç:** 03a'yı rpm ve aarch64 ile tamamlamak; SHA256SUMS Serveslot imzasıyla imzalanır.

**Önkoşul:** 03a.

**Oku:** scripts/package_linux.sh, crates/serveslot-core/src/sign.rs.

**Yapılacaklar**
- rpm (rpmbuild, ücretsiz) aynı ağaçtan; Fedora ve Rocky/Alma konteynerinde kur/çalıştır/kaldır.
- aarch64: GitHub'ın ücretsiz arm64 Linux koşucusunda (ubuntu-24.04-arm) aynı derleme ve sınama; yoksa "ölçülemedi".
- SHA256SUMS'ı `serveslotd` imza biçimiyle imzalama ve doğrulama komutu (anahtar CI secret'ı 06'da; burada geçici anahtarla sınanır).

**Bitti sayılır:** CI'da rpm ve arm64 sınamaları yeşil; results/<tarih>-linux-paket.json güncel.

**Kapsam dışı:** Paket deposu barındırma (kullanıcı kararı).
