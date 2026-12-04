# 03 — Edgeslot: kopyasız okuma ve akış kontrolü

**Amaç:** Ölçülen üst sınırı (shm-inplace, 4 MB'ta halkanın ~2 katı) ürün API'sine taşımak.

**Oku:** 02'nin devir notu; serveslot-bench/src/paths.rs (ShmInplace, kredi akışı).

**Yapılacaklar**
- Edgeslot SDK: yuvayı yerinde okuma (ödünç + doğrulama), isteğe bağlı kayıpsız kip (kredi/geri basınç);
  varsayılan davranış ve küçük kart uyumu korunur. Sonra rev yükseltme.
- Kıyas: yeni API'yle edgeslot-ring-zerocopy yolu; IPC ve gRPC kıyasları yeniden.

**Bitti sayılır:** Ürün API'siyle 4 MB'ta shm-inplace'e yakın sonuç; ölçüm repoda.

**Kapsam dışı:** Çok yayıncılı konu.
