

### faz-1/06b-kendini-guncelleme — tamam (c71431a)
- Ne var: serveslotd lib.rs `run_with_runtime(dir, cfg, stop, runtime_root, log)` + `exec_self`; main.rs `--runtime-root`; packaging/serveslotd-runtime.conf (drop-in, `current` bağlantısından başlatır); tests/runtime_update.rs; systemd_check.py çalışma zamanı bölümü
- Sonraki adımın kullanacağı: `sudo python3 scripts/systemd_check.py` 16 ölçüt (kapı ölçütü olarak kullanılabilir)
- Çalıştır: `cargo test -p serveslotd --test runtime_update -- --nocapture`
- Ölçüm: systemd altında eklenti kesintisi 28.6–30.4 ms (3 koşu), aynı pid, 0 yeniden başlatma; çöken sürüm 1 systemd yeniden başlatmasıyla geri alındı (x86 4 vCPU VM; results/2026-12-05-x86-systemd-check.json)
- Karar: D-025
- Açık: eklentiler devredilmiyor, durdurulup yeniden başlıyor; ilk açılıştaki geri almada exec başarısız olursa kötü ikili çalışmaya devam eder (uç durum)
