# 07c — Windows'ta medya hattı

**Amaç:** Medya hattı kıyası Windows'ta: bench (üç süreç, AF_UNIX / adlandırılmış boru / halkalar / gRPC) ve serveslotd altında kayıpsız konulu eklentiler.

**Önkoşul:** 07b.

**Oku:** crates/serveslot-bench/src/{pipeline,plugin}.rs; tests/media_plugins.rs; scripts/media_serveslotd.py.

**Yapılacaklar**
- `pipeline`, `plugin-*` Windows'ta (paths `Setup::consumer`/`child_args`, `paths::producer`).
- tests/media_plugins.rs Windows'ta (AppContainer altında).
- scripts/media_serveslotd.py Windows'ta (Get-Process CPU, Win32_Process pid).
- Rakip tamponları varsayılan ve 4 MiB (D-031), aynı CI işi.

**Bitti sayılır:** results/<tarih>-x86-win-medya*.json; BENCHMARKS Windows bölümüne eklenir.

**Kapsam dışı:** ACL temizliği, boşta uyandırma, Docker (07d).
