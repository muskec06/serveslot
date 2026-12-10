# 03d — Okuyucu başına imleç sayfası (lossless yalıtımı)

**Amaç:** Bir okuyucunun başka okuyucuların imlecini sahteleyememesi: her lossless okuyucunun imleci yalnız kendisinin yazabildiği ayrı bir sayfada; yayıncı ve çalışma zamanı salt okunur eşler (D-086).

**Önkoşul:** 03b.

**Oku:** crates/serveslot-proto/src/layout.rs, crates/serveslot-core/src/bus.rs, crates/serveslot-core/src/control.rs, crates/serveslot-sdk/src/ring.rs, sdk/c, sdk/python, crates/serveslot (gömülü host okuyucusu).

**Yapılacaklar**
- Düzen sürümü artar; imleç yuvaları sinyal sayfasından çıkar, her okuyucuya kendi imleç belleği (yazılabilir) verilir, yayıncıya hepsinin salt okunur eşlemesi.
- Rust, C, Python SDK'ları ve gömülü host aynı anda; eski düzen açık hatayla reddedilir.
- `hostile_plugin_on_shared_memory`: cursors-low/free/high ve lossless spam-words beklentisi 2'ye (kayıpsız, yeniden başlatmasız) çıkar.

**Bitti sayılır:** Saldırı testinde tüm lossless durumlar kayıpsız; Faz 7 lossless verimi kapı ölçütünden düşmez; check yeşil.

**Kapsam dışı:** macOS/Windows saldırgan takımı (05).
