# 02 — Edgeslot: büyük kayıt ve konu başına kapasite

**Amaç:** Faz 0'da ürün API'siyle yapılamayan 1–4 MB kayıtları çekirdekte desteklemek (D-003: önce Edgeslot).

**Oku:** Faz 0 raporu "Riskler"; Edgeslot crates/edgeslotd/src/manifest.rs (MAX_RECORD_SIZE), bus.rs,
edgeslot-proto/src/layout.rs (default_capacity).

**Yapılacaklar**
- Edgeslot'ta: kayıt üst sınırı (ör. 64 MB) ve manifestte isteğe bağlı `capacity`; küçük kart varsayılanları
  değişmez. Edgeslot'un kendi kurallarıyla (adım, check, push), sonra Serveslot'ta rev yükseltilir.
- serveslot-bench halka yolları manifest/çalışma zamanı üzerinden (from_fds atlaması yerine) 1–4 MB'ta ölçülür.

**Bitti sayılır:** 4 MB kayıt serveslotd altında akıyor; ölçüm repoda; Edgeslot rev yeni.

**Kapsam dışı:** Kopyasız okuma (03).
