# 06 — Yayın hattı (CI)

**Amaç:** `v*` etiketinde (şimdilik yalnız Linux, D-055) platform paketlerini üreten, SHA256SUMS ve imza ekleyen, taslak (draft) GitHub Release oluşturan iş akışı.

**Önkoşul:** 03 (04–05 ertelendi, D-055).

**Oku:** .github/workflows/*.yml.

**Yapılacaklar**
- .github/workflows/release.yml: derle (Linux x86_64/aarch64, macOS arm64, Windows x86_64) → paketle → kur/çalıştır sınaması → yalnızca taslak Release'e yükle.
- İmza anahtarı GitHub secret'ı olarak (kullanıcı ekler); anahtar yoksa imzasız taslak ve uyarı.
- Tekrar üretilebilirlik: aynı etiketten iki derlemenin özetleri karşılaştırılır (fark belgelenir).

**Bitti sayılır:** elle tetiklenen koşu (etiket adı v0.1.0-rc.1, git etiketi oluşturulmaz) taslak Release'i paketlerle oluşturur; iki derlemenin özetleri aynı.

**Kapsam dışı:** Taslağı yayınlamak, crates.io/PyPI'ye göndermek (kullanıcı kararı).
