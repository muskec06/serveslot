

### faz-1/06a-paket-geri-alma — tamam (da24144)
- Ne var: crates/serveslotd/src/package.rs (`command`: keygen/pack/inspect/unpack/install; DEFAULT_ROOT /var/lib/serveslot/slots, DEFAULT_TRUST_DIR /etc/serveslot/trusted); tests/package.rs; systemd_check.py paket + geri alma; docs/SERVER.md "Packages and rollback"
- Çalıştır: `cargo test -p serveslotd --test package`, `sudo python3 scripts/systemd_check.py` (12/12)
- Ölçüm: results/2026-12-04-x86-systemd-paket.json (Xeon 4 vCPU, cgroup v1 VM; systemd 255 kapta): 12/12, kötü v2 geri alındı (`crashed (Code(3))`), READY 57 ms
- Karar: D-017. 06 bölündü: 06b (kendini güncelleme) Edgeslot E-5'i bekliyor (selfupdate `edgeslotd` adını sabit kodluyor).
- Açık: systemd_check imajı yerelde varsa yeniden kurmuyor (Docker Hub 429).
