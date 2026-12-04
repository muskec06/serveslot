# Faz 0 — eski devir notları

### faz-0/01-iskelet — tamam (ba08387)
- Ne var: Cargo workspace; crates/hostslotd (lib: `server_config`, `check`, `start`, `run`; ikili `hostslotd check|run`), crates/hostslot-bench (boş iskelet), tests/smoke.rs (iki eklentili zincir, öldürülen yalnız kendisi yeniden başlar)
- Sonraki adımın kullanacağı: `hostslotd::start(dir, Config) -> (Supervisor, warnings)`; demo ikilileri `hostslot-demo-source/sink` (8 baytlık `demo/count`)
- Çalıştır: `bash scripts/check.sh`
- Ölçüm: yok
- Karar: D-006 (git CLI ile çekme; demo eklentiler hostslotd paketinde). Edgeslot rev 67939ab1 sabit.
- Açık/sorun: Edgeslot API'sinde eksik yok (run döngüsü main.rs'te, lib'de değil; hostslotd kendi döngüsünü kopyaladı — ileride Edgeslot'a `run_loop` taşınabilir). Self-update (`--runtime-root`) sarılmadı. Yerel rustc 1.97; Edgeslot 1.100.1'e sabitli ama rust-version 1.80, sorun yok.

