# Faz 5 — eski devir notları

## Faz 5 tablosu (kapı geçti 2026-12-08, D-063)

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-yukseltme-yolu](steps/faz-5/01-yukseltme-yolu.md) | tamam | (0e0cf81) |
| [02-dayaniklilik](steps/faz-5/02-dayaniklilik.md) | tamam | (cfbc870) |
| [03-gozlemlenebilirlik](steps/faz-5/03-gozlemlenebilirlik.md) | tamam | (8447674) |
| [04-fuzz](steps/faz-5/04-fuzz.md) | tamam | (c610574) |
| [05-guvenlik-gozden-gecirme](steps/faz-5/05-guvenlik-gozden-gecirme.md) | tamam | (a39285b) |
| [06-faz5-kapisi](steps/faz-5/06-faz5-kapisi.md) | tamam | (3e1b44a) |

### faz-5/01-yukseltme-yolu — tamam (0e0cf81, düzeltme 0e549f3)
- Ne var: deb postinst ve rpm %postun yükseltme/geri sürümde `systemctl try-restart`; package_linux.sh `--test-version V` (HEAD'i V olarak paketler, yayınlanmaz); scripts/upgrade_check.py (systemd'li ubuntu:24.04/fedora:42 konteyneri, eski→yeni→eski); linux.yml `upgrade` işi
- Sonraki adımın kullanacağı: upgrade_check.py içindeki systemd konteyneri kalıbı (IMAGES, ex()), örnekleyici
- Çalıştır: `bash scripts/package_linux.sh --out old && bash scripts/package_linux.sh --test-version 0.1.1 --out new && sudo python3 scripts/upgrade_check.py --old old --new new`
- Ölçüm: 28/28 iki mimaride; eklenti kesintisi deb 60–63 ms, rpm 116–186 ms (EPYC 9V74 ve arm64 koşucu, run 47907077430; results/2026-12-07-{x86,arm64}-yukseltme.json)
- Karar: D-058 (paket yükseltmesi çalışan servisi yeniden başlatır)
- Açık: yerelde fedora imajı proxy sertifikası yüzünden kurulamıyor (rpm yalnız CI'da)

### faz-5/02-dayaniklilik — tamam (cfbc870)
- Ne var: scripts/soak.py (10 src→sink çifti 4 KiB×1000/s, 5 ticker, 2 çökücü; 15 s'de bir SIGKILL, 60 s'de bir imzalı paket kur/kaldır; 10 ölçüt); serveslot-stage sink `--repeat`; linux.yml `soak` işi (`soak_minutes`, varsayılan 10)
- Sonraki adımın kullanacağı: soak.py örnekleyicisi (rss/fds/threads/shm/state) metrik alanları için referans
- Çalıştır: `sudo python3 scripts/soak.py --duration 7200`
- Ölçüm: 120 dk 10/10 iki mimaride; RSS 4298→4340 KB (x86, EPYC 7763), 3792→3824 KB (arm64); fds 95, thread 36 sabit; 479 öldürme, 80 kurulum, 39 kaldırma, kayıp 0 (run 47980925340; results/2026-12-08-{x86,arm64}-dayaniklilik.json)
- Karar: D-059 (dayanıklılık ölçütleri)
- Açık: soak kaynakları öldürmez (sıra 0'dan başlar, kayıp gibi görünür)

### faz-5/03-gozlemlenebilirlik — tamam (8447674)
- Ne var: crates/serveslotd/src/status.rs (Observer, Snapshot::to_json/to_text/to_prometheus, ControlSocket, query); `serveslotd status [--json]`, `run --metrics-file`; lib `run_observed` + `Observe`; SDK `Subscriber::published/cursors`; `Bus::topics`, `Supervisor::running_since`; SERVER.md "Status and metrics"
- Sonraki adımın kullanacağı: denetim soketi isteği tek satır (`json`/`text`, en çok 64 bayt) — fuzz hedefi adayı
- Çalıştır: `cargo test -p serveslotd --test status`; `python3 scripts/observe_overhead.py --seconds 180`
- Ölçüm: ek yük +0,02 puan CPU (0,150 → 0,171 %; metrik dosyası + saniyede 1 sorgu), sorgu medyanı 3,5 ms (Xeon @2.30GHz 4 çekirdek VM; results/2026-12-08-x86-gozlem-yuku.json)
- Karar: D-060
- Açık: kayıplı abonelerin atladığı kayıtları çalışma zamanı görmez (abone kendisi sayar); Windows'ta status yok

### faz-5/04-fuzz — tamam (c610574)
- Ne var: crates/serveslot-core/src/fuzz.rs (manifest, package, signature, message giriş noktaları; seeds, Rng, mutate; kararlı rastgele girdi testi); fuzz/ (cargo-fuzz, çalışma alanı dışında); scripts/fuzz.sh; .github/workflows/fuzz.yml (elle, `minutes`); `package::inspect_reader`, `sign::parse_public`, `Signer::from_seed`
- Sonraki adımın kullanacağı: fuzz.rs giriş noktaları kötü niyetli girdi takımı için
- Çalıştır: `bash scripts/fuzz.sh 1800` (nightly + cargo-fuzz); kısa sürüm her `cargo test`'te
- Ölçüm: hedef başına 30 dk bulgusuz: manifest 16,9 M, package 18,3 M, signature 4,2 M, message 452,7 M deneme (CI x86_64 koşucular, run 48015090829; results/2026-12-08-x86-fuzz.json)
- Bulgu: paket okuyucu kısa girdide üyenin bildirdiği boyutu (≤ 64 MiB) önden ayırıyordu → düzeltildi, gerileme testi
- Karar: D-061

### faz-5/05-guvenlik-gozden-gecirme — tamam (a39285b)
- Ne var: scripts/hostile_check.py (root; victim/hostile/forkbomb/hog yuvaları, 60 ölçüt); testee `victim`, `hostile`, `forkbomb` kipleri; manifest `limits.processes` (varsayılan 512; cgroup `pids.max`, yoksa RLIMIT_NPROC); SECURITY.md; linux.yml `hostile` işi
- Sonraki adımın kullanacağı: `sudo python3 scripts/hostile_check.py --out f.json` (kapı betiği çağırabilir)
- Çalıştır: `sudo python3 scripts/hostile_check.py`
- Ölçüm: 60/60 iki mimaride; fork bombası 507–508 süreçte durdu, bellek oburu signal 6 ile durdu (CI run 48023059220: Xeon 6975P-C x86_64, Azure arm64; results/2026-12-08-{x86,arm64}-guvenlik.json)
- Bulgu: eklenti süreç sayısı sınırsızdı (3000'e çıktı) → düzeltildi. Belgelenen sınırlar: diğer eklentilerin cmdline'ı ve fd numaraları görünür, netlink açılabilir
- Karar: D-062
- Açık: cgroup `pids.max` yolu hiçbir yerde sınanmadı (yerel ve CI koşucularında cgroup v2 devredilemiyor, RLIMIT yedeği çalıştı); GitHub özel açık bildirimi depoda kapalı (kullanıcı ayarı)

### faz-5/06-faz5-kapisi — tamam (3e1b44a)
- Ne var: scripts/gate_faz5.py (`--evidence <dir>`: upgrade/soak/guvenlik/gate-faz4-{x86,arm64}.json + fuzz.json; status testlerini kendisi koşar); docs/reports/2026-12-08-faz-5-faz-sonu.md
- Sonraki adımın kullanacağı: kanıt CI'dan: linux.yml (soak_minutes=120), fuzz.yml (minutes=30), release.yml (tag) aynı commit'te
- Çalıştır: `python3 scripts/gate_faz5.py --evidence <indirilen artefaktlar>`
- Ölçüm: 6/6; RSS 4946→5004 KB x86 (Xeon 6975P-C), 4394→4436 KB arm64; fuzz 0 bulgu; saldırgan 60/60; Faz 4 kapısı 10/10 (rc.2 taslağı) (results/2026-12-08-gate-faz5.json)
- Karar: D-063
- Açık: x86 RSS 5 MB sınırında; `pids.max` yolu sınanmadı; özel açık bildirimi kapalı; sonraki faz kullanıcı kararı
