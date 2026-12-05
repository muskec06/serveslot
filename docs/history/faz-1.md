

### faz-1/04-gunluk-kancasi — tamam (67de85b)
- Ne var: serveslot-core logfile.rs (`LineSink`, `RotatingLog::pump(src, sink)`), supervisor `Config.line_sink`; serveslotd systemd.rs `journal_sink()`; LogFollower kaldırıldı
- Sonraki adımın kullanacağı: `Config { line_sink: Some(LineSink::new(|name, line| ..)), .. }` (gömülü kip de kullanabilir)
- Çalıştır: `cargo test -p serveslotd --test smoke line_sink` · `sudo python3 scripts/systemd_check.py`
- Ölçüm: systemd_check 12/12 ok, hazır 95 ms, durma 155 ms (x86 4 vCPU VM; results/2026-12-05-x86-systemd-check.json)
- Karar: D-024 (D-011 değişti)
- Açık: satır alıcısı log iş parçacığında çağrılır; yavaş alıcı eklentiyi boru dolunca bekletir (journald datagramı hızlı)
