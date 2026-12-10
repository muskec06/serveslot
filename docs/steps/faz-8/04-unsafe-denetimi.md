# 04 — unsafe denetimi

**Amaç:** Her `unsafe` bloğunun gerekçesi var; bellek hataları sanitizer altında aranır.

**Önkoşul:** 01.

**Oku:** CLAUDE.md (`unsafe` kuralı); `rg -c unsafe crates/` çıktısı.

**Yapılacaklar**
- scripts/unsafe_audit.py: her `unsafe` geçişini listeler, SAFETY yorumu olmayanları raporlar; check.sh'a eklenir.
- Gerekçesiz bloklara gerekçe; gereksiz `unsafe` kaldırılır.
- ring/mmap ve ffi testleri ASan ve TSan altında (nightly yalnız CI'da), Miri'nin çalışabildiği saf kısımlar Miri ile.

**Bitti sayılır:** Gerekçesiz unsafe 0; sanitizer koşuları temiz, sonuç results/'ta.

**Kapsam dışı:** Davranış değişikliği gerektiren yeniden tasarım (bulgu varsa ayrı adım).
