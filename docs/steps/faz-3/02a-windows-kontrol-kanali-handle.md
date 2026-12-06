# 02a — Windows: kontrol kanalı ve handle geçişi (proto/SDK)

**Amaç:** `serveslot_proto::platform` Windows uygulaması: kontrol kanalı, paylaşımlı bellek bölümü, handle geçişi; Linux/macOS davranışı aynı.

**Önkoşul:** 01 (windows-kirilma.md tasarım notu).

**Oku:** crates/serveslot-proto/src/platform/; crates/serveslot-proto/src/wire.rs; crates/serveslot-sdk/src/ring.rs.

**Yapılacaklar**
- Kontrol kanalı (01'deki seçim) + mesaj çerçevesi (akışta 4 bayt uzunluk, macOS'taki gibi).
- `shared_memory`: `CreateFileMappingW` (adsız bölüm) + `MapViewOfFile`; salt-okur görünüm (`FILE_MAP_READ`) yazma yetkisinin yerine.
- Handle geçişi: fd listesi yerine handle değerleri; eklenti tarafı yalnız aldığı değerleri kullanır. Kalıcı seçim DECISIONS'a.
- Unix tarafı değişmez (A/B: Linux fanout K=4 ve medya hattı CPU, %5 sınırı).

**Bitti sayılır:** proto/sdk testleri Windows CI'da yeşil; Linux A/B results/'ta.

**Kapsam dışı:** Uyandırma (03), çekirdek süpervizörü (02b).
