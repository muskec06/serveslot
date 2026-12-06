
### faz-2/08-faz2-kapisi — tamam (deeccc2)
- Ne var: scripts/gate_faz2.py (9 ölçüt, macOS; launchd_check sudo ile); macos.yml `gate` işi (`inputs.job`: bench|gate|both); large_records.py ve media_serveslotd.py macOS'ta; serveslot-stage `SERVESLOT_BENCH_SOCKBUF`; docs/steps/faz-3/01–08; rapor docs/reports/2026-12-06-faz-2-faz-sonu.md
- Sonraki adımın kullanacağı: macos.yml (windows.yml şablonu), scripts/ci_build.py, gate_faz2.py (gate_faz3 şablonu)
- Çalıştır: `gh api -X POST repos/muskec06/serveslot/actions/workflows/macos.yml/dispatches -f ref=<dal> -f 'inputs[job]=gate'`; Linux: `sudo python3 scripts/gate_faz1.py`
- Ölçüm: macOS (Apple M1 Virtual) gate_faz2 9/9: kayıpsız konu vs soket (4 MiB) 1.9–3.6×, medya CPU 15.7 vs 19.2 ms; Linux (Xeon VM) gate_faz1 9/9 (results/2026-12-06-*-gate-*.json)
- Karar: D-032 (kapı geçti), D-033 (kullanıcı: devam, Faz 3 Windows, GitHub Actions)
- Açık: Linux sdks testi bir kez yük altında 60 s zaman aşımı (tekrarda 6/6 geçti)
