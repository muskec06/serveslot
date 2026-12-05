

### faz-2/03a-macos-bellek-ve-sinyal — tamam (40e6802)
- Ne var: crates/serveslot-proto/src/platform/macos.rs (`STREAM`, `control_pair` + SO_NOSIGPIPE, `shared_memory`/`shared_memory_ro` POSIX shm, `wait`/`wake_all` `__ulock`); wire.rs akış çerçevesi (`recv_stream`, `recv_exact`); bus.rs başlığı eşlemeyle yazar; CI'da `cargo test -p serveslot-proto -p serveslot-sdk`
- Sonraki adımın kullanacağı: `serveslot_core::platform` için `macos/` (sandbox, limits, child) — çekirdek derlenince bus testleri macOS'ta
- Çalıştır: push main → Actions "macos"; yerelde `cargo check --target aarch64-apple-darwin -p serveslot-sdk`
- Ölçüm: macOS 15.8.2 arm64: proto 6, sdk 12+1 test yeşil (results/2026-12-05-arm64-macos-proto-sdk.json)
- Karar: 03 → 03a; C/Python SDK → 05b
- Açık: çekirdekte ayrıca devices.rs (openpt, ioctl genişliği), `pipe_with`, `set_child_subreaper` macOS'ta yok (CI açıklamaları)
