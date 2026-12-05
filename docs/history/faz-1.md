

### faz-1/05-sdk-c-python — tamam (e327e30)
- Ne var: examples/polyglot/relay.{c,py}; crates/serveslot-stage/tests/polyglot.rs (Rust→C→Python→Rust, gövde denetimi + etiket); scripts/sdk_path.sh; C ABI v1 (ffi.rs: serveslot_last_error, serveslot_event, serveslot_abi_version/version, serveslot_lost); tests/c/abi.c (.so'ya bağlı C programı)
- Sonraki adımın kullanacağı: `serveslotd` lib (check/start/run); stage sink JSON'unda `bad`, `tags`
- Çalıştır: `cargo test -p serveslot-stage --test polyglot`, `cargo test -p serveslot`
- Karar: D-016 SDK dosyaları kopyalanmaz (sabit rev); ABI sürüm 1.
- Açık: Python eklentisi betiğini ve edgeslot.py'yi slot klasöründe tutmalı (Landlock); ölçüm yapılmadı (Python hızı ölçülmedi).
