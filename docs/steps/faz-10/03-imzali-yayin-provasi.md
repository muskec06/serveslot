# 03 — İmzalı yayın provası ve yayın kılavuzu

**Amaç:** release.yml'nin imza yolu gerçek anahtar olmadan uçtan uca sınanır; yayıncı (kullanıcı) için adım adım kılavuz yazılır.

**Önkoşul:** 02.

**Oku:** .github/workflows/release.yml, docs/PACKAGE.md (imza, `verify-sums`), D-099 (anahtar kapsamı).

**Yapılacaklar**
- release.yml'ye `rehearse` girdisi: koşu içinde geçici `serveslotd keygen --allow serveslotd` anahtarı üretir (yalnız o koşuda, artefakta girmez), SHA256SUMS'u imzalar, `serveslotd verify-sums` ile her paketi doğrular; taslak yayın oluşturmaz.
- docs/RELEASING.md: gerçek anahtarın üretimi (çevrimdışı), saklanması, `SERVESLOT_RELEASE_KEY` sırrının girilmesi, rc → v0.1.0 adımları, geri çekme ve anahtar döndürme.
- Anahtar yoksa normal yayın koşusu imzasız taslak üretir ve bunu açıkça yazar (bugünkü davranış korunur).

**Bitti sayılır:** prova koşusu yeşil (results/<tarih>-yayin-provasi.json: her paket doğrulandı, kapsam dışı anahtarın imzası reddedildi); RELEASING.md repoda.

**Kapsam dışı:** Gerçek yayın anahtarı, yayınlama (kullanıcı kararı).
