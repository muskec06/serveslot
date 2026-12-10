# Faz 7 — eski devir notları

### faz-7/01a-kayipsiz-gomulu-host — tamam (1bb9458)
- Ne var: serveslot-core bus.rs (`AppFlow`, `APP_CURSOR`, `Bus::with_app`), `Config::app`; serveslot lib.rs (`HostBuilder::lossless`, uygulama okuyucu yuvası, ikinci okuyucu reddi), sdk `cursor_in_use`; ffi.rs (`serveslot_start_lossless`, `serveslot_publisher_set_timeout`, `serveslot_publish` → 1); serveslot.h; EMBEDDING.md "Lossless topics"
- Sonraki adımın kullanacağı: lossless protokol sdk ring.rs'de (`scan`/`wait_room`, katılma `joins`, imleç 0 = boş, `next+1` yazılır); C/Python SDK şu an lossless konuyu kayıplı okur/yazar
- Çalıştır: `cargo test -p serveslot --test embedded lossless`
- Ölçüm: yok (kıyas 01c'de)
- Karar: D-076; adım 01 → 01a/01b/01c bölündü (C/Python SDK'ları kayıpsız değil)
- Açık/sorun: yok

### faz-7/01b-sdk-kayipsiz — tamam (ac81ed9)
- Ne var: sdk/c/serveslot_plugin.h protokol 4 (`ssp__open` akış alanları + katılma, `ssp__moved`, `ssp__scan`, `ssp__wait_room`, `ssp_send_timeout`, `ssp_close` imleci bırakır; `ssp__wait_on/wake_on` kelime + Windows olayı); sdk/python/serveslot_plugin.py protokol 4 (`Topic._wait_room`, `_moved`, `close`, `send(timeout=)`); counter örnekleri özetten sonra konuyu kapatır; tests/sdks.rs `lossless_*` (8'lik halka, yayıncı tam hız, Rust/C/Python)
- Sonraki adımın kullanacağı: invert.c `ssp_send`, posterize.py `send` lossless konuda bekler; chain.py `write_slots`'a `lossless = true` eklenecek
- Çalıştır: `cargo test -p serveslot-core --test sdks lossless`
- Ölçüm: protokol 3 SDK'larıyla aynı test C abonede 1098/2598 kayıp, protokol 4 ile 0 (yerel, root kapsayıcı)
- Karar: D-077
- Açık/sorun: Python'da bellek çiti yok (arm64'te sıralama varsayımı damga kontrolüne dayanır)
