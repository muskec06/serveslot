# 01 — CHANGELOG ve belge tutarlılığı

**Amaç:** v0.1.0 notları Faz 5–9'u (sağlamlık, masaüstü akışı, güvenlik sertleştirmesi, ödünç API'si) kapsar; README ve docs/ içindeki her sayı bir results/ dosyasına, her komut var olan bir betiğe dayanır.

**Önkoşul:** Faz 9 kapısı (D-111, D-112), kullanıcı kararı D-112.

**Oku:** CHANGELOG.md, README.md, docs/VERSIONING.md, docs/BENCHMARKS.md (grep ile), docs/history/faz-5..9.md'nin devir notları (grep "Ne var").

**Yapılacaklar**
- CHANGELOG [0.1.0]: Faz 5–9'un kullanıcıya görünen değişiklikleri (Added/Changed/Security); protokol 5, katman 2, C ABI 1 açıkça.
- `scripts/docs_check.py`: README ve docs/*.md'de anılan `results/...json` dosyaları var mı, `scripts/...` ve `examples/...` yolları var mı, iç bağlantılar kırık mı; check.sh'e eklenir.
- Eski kalmış ifadeler düzeltilir (ör. "not yet the SDK path" türü).

**Bitti sayılır:** `python3 scripts/docs_check.py` 0 hata, check.sh'te; CHANGELOG Faz 5–9'u kapsıyor.

**Kapsam dışı:** Yeni ölçüm, yeni özellik.
