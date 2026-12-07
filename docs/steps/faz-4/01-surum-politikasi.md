# 01 — Sürüm politikası ve değişiklik günlüğü

**Amaç:** v0.1.0 için sürüm numarası, desteklenen Rust sürümü (MSRV), kararlılık sözü ve CHANGELOG düzeni belirlenir.

**Önkoşul:** Faz 3 kapısı (D-049).

**Oku:** Cargo.toml (workspace), crates/*/Cargo.toml, README.md "Status".

**Yapılacaklar**
- Workspace sürümü tek yerden (`workspace.package.version`); `serveslotd --version` ve SDK'lar aynı sürümü gösterir.
- MSRV ölçülür (en eski derleyen stable) ve `rust-version` yazılır; CI'da MSRV derlemesi.
- CHANGELOG.md (Keep a Changelog biçimi), v0.1.0 girdisi Faz 0–3'ten.
- Kararlılık: manifest biçimi, kontrol protokolü ve C ABI için sürümleme kuralı (docs/).

**Bitti sayılır:** `serveslotd --version` = workspace sürümü; MSRV CI'da yeşil; CHANGELOG var.

**Kapsam dışı:** Paketleme; yayın.
