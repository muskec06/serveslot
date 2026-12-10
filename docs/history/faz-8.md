# Faz 8 — eski devir notları

### faz-8/01-tehdit-modeli — tamam (ece4685)
- Ne var: docs/THREAT_MODEL.md (varlıklar, 4 saldırgan, 12 güven sınırı B1–B12, her biri test adıyla ya da eksik → adım); SECURITY.md bağlantısı
- Sonraki adımın kullanacağı: B12 → 02 (RUSTSEC), B5/B6 → 03, B11 → 04, B1/B2 macOS/Windows → 05, B7–B10 → 06
- Çalıştır: yok (belge)
- Ölçüm: yok
- Karar: yok (sınır listesi kapı adımında gate_faz8.py ölçütlerine bağlanır)
- Açık/sorun: paket yolunda sürüm düşürme koruması bulunamadı (B7/B8, 06'ya yazıldı); B10 slots klasörü yalnız izinle korunuyor
