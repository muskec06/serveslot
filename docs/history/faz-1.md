

### faz-1/07b-medya-hatti-serveslotd — tamam (3d853d6)
- Ne var: crates/serveslot-bench/src/plugin.rs (`plugin-src/filter/sink`, kayıpsız konu, yerinde okuma); scripts/media_serveslotd.py; tests/media_plugins.rs; rapor docs/reports/2026-12-05-faz-1-ara-2.md
- Sonraki adımın kullanacağı: `python3 scripts/media_serveslotd.py --out ...` satırı `serveslotd-lossless` (10b ölçüt 5)
- Çalıştır: `python3 scripts/media_serveslotd.py --out results/<tarih>-x86-medya-serveslotd.json` (~8 dk)
- Ölçüm (results/2026-12-05-x86-medya-serveslotd.json, Xeon 4 vCPU VM, aynı koşu): serveslotd 72.1 fps / 16.3 CPU ms/çerçeve / 30 fps p50 15.7 ms; doğrudan kayıpsız 71.0 / 16.1 / 15.8; soket 64.0 / 19.8 / 19.0
- Karar: yok (daemon+sanal alan ek maliyeti gürültü içinde).
- Açık: CPU ölçüm yöntemi farklı (/proc penceresi vs getrusage); VM bugün 07a'dan yavaş.
