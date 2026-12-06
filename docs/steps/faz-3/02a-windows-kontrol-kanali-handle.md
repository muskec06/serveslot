# 02a — Windows: kontrol kanalı ve handle geçişi (proto)

**Amaç:** `serveslot_proto::platform` Windows uygulaması: kontrol kanalı, paylaşımlı bellek bölümü, handle geçişi; Linux/macOS davranışı aynı.

**Önkoşul:** 01 (windows-kirilma.md tasarım notu).

**Oku:** crates/serveslot-proto/src/platform/; crates/serveslot-proto/src/wire.rs.

**Yapılacaklar**
- Kontrol kanalı (01'deki seçim) + mesaj çerçevesi (akışta 4 bayt uzunluk, macOS'taki gibi).
- `shared_memory`: `CreateFileMappingW` (adsız bölüm) + `MapViewOfFile`; salt-okur görünüm (`FILE_MAP_READ`) yazma yetkisinin yerine.
- Handle geçişi: fd listesi yerine handle değerleri; eklenti tarafı yalnız aldığı değerleri kullanır. Kalıcı seçim DECISIONS'a.
- `wait`/`wake_all` geçici: kısa uykulu yoklama (03 olaylarla değiştirir).
- Unix tarafı değişmez (proto testleri Linux/macOS'ta aynen geçer).

**Bitti sayılır:** serveslot-proto testleri Windows CI'da yeşil; Linux ve macOS yeşil.

**Kapsam dışı:** SDK (02b), uyandırma (03), çekirdek (02c).
