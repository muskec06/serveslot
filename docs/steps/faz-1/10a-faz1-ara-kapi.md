# 10a — Faz 1 ara kapısı (çekirdek istekleri beklenirken)

**Amaç:** Çekirdek değişikliği gerektirmeyen Faz 1 ölçütlerini uçtan uca sınamak; eksikleri adıyla kaydetmek.

**Oku:** results/ altındaki Faz 1 sonuçları; docs/reports; docs/plans/edgeslot-istekleri.md.

**Yapılacaklar**
- `scripts/gate_faz1.py`: gate_faz0 ölçütleri + C/Python eklentisi ve C ABI, paket geri alma (systemd),
  cgroup v2, medya hattı farkı, belge komutları; E-1/E-2'ye bağlı ölçütler "pending".
- Faz 2 (macOS) taslağı: docs/plans/faz-2-taslak.md (adım dosyaları 10b'de yazılır).
- Faz raporu (ara kapı); karar: Faz 2'ye geçilmez, 10b beklenir.

**Bitti sayılır:** Kapı sonucu repoda (verdict: pending veya passed), rapor ve Faz 2 taslağı hazır.

**Kapsam dışı:** Yayın ve lisans (D-001); Edgeslot çekirdek değişikliği.
