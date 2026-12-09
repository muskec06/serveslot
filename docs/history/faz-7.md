# Faz 7 — eski devir notları

### faz-7/01a-kayipsiz-gomulu-host — tamam (1bb9458)
- Ne var: serveslot-core bus.rs (`AppFlow`, `APP_CURSOR`, `Bus::with_app`), `Config::app`; serveslot lib.rs (`HostBuilder::lossless`, uygulama okuyucu yuvası, ikinci okuyucu reddi), sdk `cursor_in_use`; ffi.rs (`serveslot_start_lossless`, `serveslot_publisher_set_timeout`, `serveslot_publish` → 1); serveslot.h; EMBEDDING.md "Lossless topics"
- Sonraki adımın kullanacağı: lossless protokol sdk ring.rs'de (`scan`/`wait_room`, katılma `joins`, imleç 0 = boş, `next+1` yazılır); C/Python SDK şu an lossless konuyu kayıplı okur/yazar
- Çalıştır: `cargo test -p serveslot --test embedded lossless`
- Ölçüm: yok (kıyas 01c'de)
- Karar: D-076; adım 01 → 01a/01b/01c bölündü (C/Python SDK'ları kayıpsız değil)
- Açık/sorun: yok
