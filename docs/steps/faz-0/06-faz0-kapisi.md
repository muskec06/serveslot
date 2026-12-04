# 06 — Faz 0 kapısı

**Amaç:** Hostslot'un varlık sebebi kanıtlandı mı? (D-004)

**Oku:** docs/PROJECT.md "Fazlar"; results/ altındaki 02–05 sonuçları.

**Yapılacaklar**
- `scripts/gate_faz0.py`: kıyasları yeniden koşturur ve kapı ölçütlerini denetler: büyük kayıtta (≥64 KB)
  kopyasız yol Unix soketten ve gRPC'den hızlı ve az CPU'lu; native hesap WASM'den hızlı; sunucu kipinde
  100 eklenti; gömülü kipte çökme sonrası uygulama ayakta.
- Faz raporu; Faz 1 adım dosyaları ölçümlere göre; devam / yön değiştir / dur kullanıcıya sorulur.
  Üstünlük ölçülemediyse rapor bunu açıkça yazar ve yön değişikliği önerir.

**Bitti sayılır:** Kapı sonucu (geçti/geçmedi) repoda, rapor ve Faz 1 taslağı hazır.

**Kapsam dışı:** Yayın (D-001).
