# Faz 0 — eski devir notları

### faz-0/01-iskelet — tamam (ba08387)
- Ne var: Cargo workspace; crates/hostslotd (lib: `server_config`, `check`, `start`, `run`; ikili `hostslotd check|run`), crates/hostslot-bench (boş iskelet), tests/smoke.rs (iki eklentili zincir, öldürülen yalnız kendisi yeniden başlar)
- Sonraki adımın kullanacağı: `hostslotd::start(dir, Config) -> (Supervisor, warnings)`; demo ikilileri `hostslot-demo-source/sink` (8 baytlık `demo/count`)
- Çalıştır: `bash scripts/check.sh`
- Ölçüm: yok
- Karar: D-006 (git CLI ile çekme; demo eklentiler hostslotd paketinde). Edgeslot rev 67939ab1 sabit.
- Açık/sorun: Edgeslot API'sinde eksik yok (run döngüsü main.rs'te, lib'de değil; hostslotd kendi döngüsünü kopyaladı — ileride Edgeslot'a `run_loop` taşınabilir). Self-update (`--runtime-root`) sarılmadı. Yerel rustc 1.97; Edgeslot 1.100.1'e sabitli ama rust-version 1.80, sorun yok.

### faz-0/02-kiyas-duzenegi — tamam (0036f81)
- Ne var: crates/hostslot-bench (paths.rs: `Path`, `Producer`, `Consumer`; sys.rs: getrusage/futex), scripts/bench_ipc.sh, tests/quick.rs
- Sonraki adımın kullanacağı: `Path` enum'a yeni yol + `Producer::send`/`Consumer::recv`; kayıt biçimi `seq|stamp|gövde`, JSON `points[]`
- Çalıştır: `bash scripts/bench_ipc.sh` (~2.5 dk)
- Ölçüm (results/2026-12-04-x86-ipc-kiyas.json, Xeon 2.3 GHz 4 vCPU VM, medyan, azami hız): 4K halka 6.4–6.5 GB/s, en iyi std (pipe) 3.0; 64K ring-copy 13.6 / seqpacket 7.8; 1M 12.6 / stream 5.9; 4M shm-inplace 16.7, Edgeslot halkası 7.6–7.8, stream 4.0. CPU/GB halkada 2–4 kat az.
- Üstün olmayan: sabit hızda (4K–64K) CPU ve p50 hepsinde eşit (uyanma baskın); azami yükte halkanın p50'si 1M/4M'de soketten kötü (8 yuvalık kuyruk derinliği); 4M'de RSS 35–39 MB vs 6 MB; `send_with` (yerinde doldurma) 64K–1M'de ring-copy'den yavaş, nedeni araştırılmadı; VM gürültüsü min–maks ±%30.
- Karar: D-007. Açık (Edgeslot'ta yapılacak): manifest kayıt sınırı 64 KB; yerinde okuma (kopyasız) API'si yok; halka kayıplı, geri basınç yok. Kopyasız okuma 4M'de 2.2 kat fark ediyor.

