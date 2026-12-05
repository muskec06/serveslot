

### faz-2/04-macos-sandbox — tamam (3b2b1a8)
- Ne var: core/src/platform/seatbelt.rs (`profile`, `spellings`, `quote`; Linux'ta da birim testli), platform/macos/{sandbox.rs (`Support`, `Prepared::command` → sandbox-exec, `try_seatbelt`), child.rs, limits.rs (RLIMIT_DATA)}; `Support::{files,net,syscalls,warnings,json_fields}` iki platformda; `child::{cloexec_pipe, become_subreaper}`
- Sonraki adımın kullanacağı: macos/limits.rs (`detect`/`prepare`), macos/child.rs `ChildSetup::run` (ebeveyn ölümü izleme yok → 05)
- Çalıştır: Actions "macos" (workflow_dispatch dal için); yerelde `cargo clippy --target aarch64-apple-darwin -p serveslot-core --all-targets`
- Ölçüm: macOS 15.8.2 arm64: core lib 42, sandbox 4/4 (dosya EPERM, ağ reddi), bus 2/2 süreçler arası (results/2026-12-05-arm64-macos-sandbox.json)
- Karar: D-029 (sandbox-exec ile başlatma)
- Açık: Seatbelt/SBPL belgesiz ve sandbox-exec "deprecated" (risk); macOS'ta sistem çağrısı filtresi yok; devices.rs private_dev testi ve sdks testi macOS'ta kırmızı (05/05b); serveslotd macOS'ta derlenmiyor (06)
