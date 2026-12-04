# 04b — Sunucu kipi: 100 eklenti yük testi ve uzun koşu

**Amaç:** Ölçek: çok eklentide açılış, bellek, yeniden başlatma; uzun koşuda sızıntı yok.

**Oku:** 04a'nın devir notu; scripts/systemd_check.py.

**Yapılacaklar**
- Yük testi: 100 eklenti; açılış süresi (READY'ye kadar), toplam bellek, eklenti başına ek yük,
  eklenti çökmelerinde yeniden başlatma (diğerleri etkilenmez).
- Uzun koşu (≥1 saat): hostslotd RSS ve fd sayısı eğilimi (çöken/yeniden başlayan eklentilerle).
- results/<tarih>-x86-sunucu-yuk.json; tek komut.

**Bitti sayılır:** 100 eklenti ve ≥1 saat ölçümü repoda; sızıntı varsa kaydı.

**Kapsam dışı:** Filo yönetimi, uzaktan güncelleme.
