

### faz-2/02b-platform-arayuzu-cekirdek — tamam (07481fe)
- Ne var: crates/serveslot-core/src/platform/{mod.rs, linux/{child.rs, sandbox.rs, sandbox_tables.rs, limits.rs}}; child.rs: `ChildSetup`, `private_dev`, `probe_*`, `mark_inherited_cloexec`, `protect_from_oom_killer`, `reopen_read_only`; lib.rs `pub use platform::{limits, sandbox}`; sdk/sys.rs Linux dışı `Unsupported` taslakları
- Sonraki adımın kullanacağı: `platform/macos/` aynı adlarla (child, sandbox, limits) + proto `platform/macos.rs`
- Çalıştır: `bash scripts/check.sh`
- Ölçüm: yok (davranış değişmedi; sandbox ve smoke testleri yeşil)
- Karar: —
- Açık: `Isolation`/`Support` alanları Linux kavramları (landlock_abi, seccomp); macOS'ta karşılıkları 04'te
