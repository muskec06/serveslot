# 02 — Bağımlılık açıkları (RUSTSEC)

**Amaç:** Bilinen açıklı bir crate'e bağımlılık CI'da yakalanır.

**Önkoşul:** 01.

**Oku:** scripts/license_audit.py, .github/workflows/linux.yml (`audit` işi), Cargo.lock (yalnız sayım).

**Yapılacaklar**
- RUSTSEC danışma veritabanına karşı tarama (cargo-deny advisories veya cargo-audit; standart dışı araç yalnız CI'da kurulur, çekirdeğe girmez); her push ve haftalık zamanlanmış koşu.
- Bulguda CI kırmızı; istisna yalnız gerekçeli satırla (deny.toml/audit.toml).
- Sonuç results/'ta.

**Bitti sayılır:** CI adımı yeşil; ilk tarama sonucu results/'ta.

**Kapsam dışı:** Bağımlılık yükseltmeleri (bulgu varsa ayrı adım).
