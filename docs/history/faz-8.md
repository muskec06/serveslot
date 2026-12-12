# Faz 8 — eski devir notları

### faz-8/01-tehdit-modeli — tamam (ece4685)
- Ne var: docs/THREAT_MODEL.md (varlıklar, 4 saldırgan, 12 güven sınırı B1–B12, her biri test adıyla ya da eksik → adım); SECURITY.md bağlantısı
- Sonraki adımın kullanacağı: B12 → 02 (RUSTSEC), B5/B6 → 03, B11 → 04, B1/B2 macOS/Windows → 05, B7–B10 → 06
- Çalıştır: yok (belge)
- Ölçüm: yok
- Karar: yok (sınır listesi kapı adımında gate_faz8.py ölçütlerine bağlanır)
- Açık/sorun: paket yolunda sürüm düşürme koruması bulunamadı (B7/B8, 06'ya yazıldı); B10 slots klasörü yalnız izinle korunuyor

### faz-8/02-bagimlilik-aciklari — tamam (2eebc19)
- Ne var: scripts/rustsec_audit.py (cargo audit --json sarmalayıcı; açık ve yanked → FAIL, ürün/bench ayrımı), scripts/rustsec_ignore.txt (boş, gerekçe zorunlu), .github/workflows/audit.yml (her push + haftalık)
- Sonraki adımın kullanacağı: rustsec.json artifact'ı (gate_faz8.py)
- Çalıştır: `python3 scripts/rustsec_audit.py` (cargo-audit 0.23.0 gerekir)
- Ölçüm: ilk tarama 20 bulgu: 17 açık yalnız bench'te (wasmtime 49.0.7 ×14, serde_json 1.0.154 ×3), ürünün kullandığı serde 1.0.229 yanked; düzeltme sonrası 0 (results/2026-12-10-x86-rustsec.json)
- Karar: D-084
- Açık/sorun: yok

### faz-8/03a-paylasimli-bellek-saldirilari — tamam (ba0579b)
- Ne var: testee `ringattack` kipi (7 saldırı), sdk `Client::open_raw` (gizli, unix), sdks.rs `hostile_plugin_on_shared_memory` (C/Py/Rust kurbanlar, yeniden başlatma 0 şartı)
- Sonraki adımın kullanacağı: `SERVESLOT_ATTACK_ONLY=<kip>` tek saldırı, `SERVESLOT_ATTACK_OUT` JSON satırları
- Çalıştır: `cargo test -p serveslot-core --test sdks hostile_plugin_on_shared_memory`
- Ölçüm: 9 durum, 0 çökme; takılma: lossy zero-waiters'ta Rust abonesi; lossless freeze/cursors-low/zero-waiters'ta tüm okuyucular (results/2026-12-10-x86-paylasimli-bellek-saldirilari.json, x86 Xeon 2,3 GHz konteyner)
- Karar: D-085 (03 bölündü: 03b düzeltme, 03c fuzz)
- Açık/sorun: önceki bir turda Py lossless spam-words'te 24 kayıp gördü, tekrarlanmadı (03b'de izlenecek)

### faz-8/03b-paylasimli-bellek-duzeltmeler — tamam (0af6637)
- Ne var: ring.rs `Subscriber::wait_for` uyarlanır dilim (SLICE_MIN 5 ms/SLICE_MAX 4 s), C `ssp_recv` aynısı (`slice_ns`); supervisor.rs `restart_stalled_readers` + `Config::lossless_stall` (10 s); bus.rs `Topic::blocking_readers` (sahipsiz yuvaları temizler)
- Sonraki adımın kullanacağı: saldırı testi beklenti düzeyleri (2/1/0); 03d cursors-* durumlarını 2'ye çıkarır
- Çalıştır: `cargo test -p serveslot-core --test sdks hostile_plugin_on_shared_memory`
- Ölçüm: 9 durumda çökme 0; takılma yalnız garbage-ring (beklenen) ve cursors-low (bilinen sınır) (results/2026-12-10-x86-paylasimli-bellek-duzeltmeler.json, x86 Xeon 2,3 GHz konteyner)
- Karar: D-086; 03d adımı eklendi; ara rapor docs/reports/2026-12-10-faz-8-ara.md
- Açık/sorun: imleç sahteleme lossless'ta kayıp yaptırabilir (03d); boşta uyanma CI idle_cost'ta doğrulanacak

### faz-8/03c-halka-fuzz — tamam (949c138)
- Ne var: crates/serveslot-core/src/fuzz.rs `ring` (girdi: kayıt boyu/kapasite/lossless/imleç baytı + halka + sinyal sayfası + 11 baytlık adımlar: oku, halka/sinyal sözcüğü yaz, kısa bekle), `ring_seed`, test `ring_seed_delivers_records`; fuzz/fuzz_targets/ring.rs, fuzz/seeds/ring (4 tohum); fuzz.sh ve fuzz.yml matrisine eklendi
- Sonraki adımın kullanacağı: `serveslot_core::fuzz::ring` (03d düzen değişince girdi biçimi güncellenir)
- Çalıştır: `bash scripts/fuzz.sh 1800 ring` (nightly + cargo-fuzz)
- Ölçüm: 30 dk, 9,72 M çalıştırma, bulgu yok, en çok 446 MB (results/2026-12-10-x86-fuzz-ring.json, x86 Xeon 2,1 GHz konteyner)
- Karar: yok; yalnız Unix (Windows okuyucusu 05'te)
- Açık/sorun: C SDK okuyucusu (sdk/c başlığı) fuzz edilmedi, saldırı testinde sınanıyor

### faz-8/03d-okuyucu-imlec-sayfalari — tamam (b111eff)
- Ne var: düzen 2 / protokol 5: layout.rs `CURSOR_PAGE_LEN`, `MAX_CURSORS`=64, wire `MAX_FDS`=68; sdk `TopicFds` + `Publisher::open`/`Subscriber::open`, `cursor_value`; bus.rs `Topic::cursor_page`/`cursor_pages_ro`; control.rs sayfaları Granted ile yollar (v3–4 kayıplı okur); C (`cursors[]`, `ncursors`) ve Python (`_pages`) SDK; gömülü host ve bench
- Sonraki adımın kullanacağı: unsafe noktaları değişmedi; yeni eşleme yalnız `Mapping::new` üzerinden
- Çalıştır: `cargo test -p serveslot-core --test sdks hostile_plugin_on_shared_memory`
- Ölçüm: 9 saldırının 8'inde C/Python/Rust kurbanlar 1500 kaydı kayıpsız, yeniden başlatmasız aldı; lossless verim eski/yeni aynı aralıkta (results/2026-12-11-x86-imlec-sayfalari.json, x86 Xeon 2,1 GHz konteyner)
- Karar: D-088 (D-086'nın imleç sınırı kapandı); bekçi süresi en uzun uyku diliminden (4 s) büyük olmalı
- Açık/sorun: Python SDK bekleyen sayacı atomik değil (05'e yazıldı); saldırı testi yalnız Linux'ta

### faz-8/04-unsafe-denetimi — tamam (ba0dbbc)
- Ne var: scripts/unsafe_audit.py (her `unsafe` + SAFETY/`# Safety` kuralı, `--json`), check.sh `unsafe-audit` aşaması; scripts/sanitize.sh (ASan/TSan, proto+sdk+serveslot testleri), .github/workflows/sanitize.yml (haftalık + elle)
- Sonraki adımın kullanacağı: yeni `unsafe` gerekçesiz eklenirse check kırmızı; ioctl sabitleri `rustix::ioctl::Opcode` tipinde
- Çalıştır: `python3 scripts/unsafe_audit.py --list` · `bash scripts/sanitize.sh thread`
- Ölçüm: 258 unsafe (blok 235, fn 19, impl 4), gerekçesiz 49→0 (results/2026-12-11-x86-unsafe-denetimi.json); ASan ve TSan temiz (results/2026-12-11-x86-asan.json, -tsan.json; x86 Xeon konteyner, nightly)
- Karar: D-089; Miri uygulanmaz (tüm unsafe syscall/mmap sınırında)
- Açık/sorun: C programı testi (iç içe cargo derlemesi) sanitizer altında atlanır; bulgu çıkmadı, davranış değişmedi

### faz-8/05a-paylasimli-bellek-macos-windows — tamam (b344c37)
- Ne var: testee `ringattack` SDK `Mapping` ile (Unix + Windows, Windows'ta notify olayı kaydı); sdks.rs `hostile_plugin_on_shared_memory` tüm platformlarda; Python `_add` (atomik bekleyen sayacı); adım 05 → 05a/05b
- Sonraki adımın kullanacağı: testee yoklama kipleri (`fs-probe`, `net-probe`, `sys-probe`) macOS/Windows'ta da derleniyor
- Çalıştır: `cargo test -p serveslot-core --test sdks hostile_plugin_on_shared_memory`
- Ölçüm: 9 saldırının 8'inde üç kurban kayıpsız, yeniden başlatmasız: Linux (x86 Xeon konteyner), macOS-15 arm64 ve Windows-2025 x86 CI; Python sayacı düz 24–36 bin kayıp güncelleme → atomik 0 (results/2026-12-11-x86-python-bekleyen-sayac.json)
- Karar: D-090; ara rapor docs/reports/2026-12-11-faz-8-ara.md
- Açık/sorun: Windows'ta Python sayacı düz (≤2 ms gecikme, THREAT_MODEL B6)

### faz-8/05b-macos-windows-saldirgan — tamam (25d9949)
- Ne var: testee `hostile` (macOS/Windows: `hostile_desktop::run`) ve taşınabilir `victim`; sandbox.rs `hostile_plugin_is_contained`, `fork_bomb_stays_inside_its_plugin`; Windows limits.rs `job_limits` (ActiveProcessLimit), macOS limits.rs `group_size` + `enforce` süreç sayımı; SECURITY.md "macOS and Windows"
- Sonraki adımın kullanacağı: yok (paket saldırıları platformdan bağımsız)
- Çalıştır: `cargo test -p serveslot-core --test sandbox` (macOS/Windows)
- Ölçüm: 11 (macOS) / 10 (Windows) saldırının hepsi reddedildi, yalnız macOS görev bilgisi okunuyor; çatal bombası Windows'ta 31 çocukta durdu, macOS'ta öldürüldü (results/2026-12-11-macos-windows-saldirgan.json, macos-15 arm64 ve windows-2025 x86 CI)
- Karar: D-091
- Açık/sorun: macOS'ta süreç grubundan çıkan çocuk sayılmaz; sınır tick başına (SECURITY.md)

### faz-8/06a-paket-guncelleme-saldirilari — tamam (6276c7e)
- Ne var: install.rs `version_cmp`, `Policy`, `install_with` (eski sürümü reddeder); package.rs `MAX_MANIFEST`/`MAX_SUMS` başlıkta denetlenir; serveslotd `install --allow-downgrade`; tests/package_attacks.rs (3 test); SECURITY.md "Slots folder", THREAT_MODEL B7–B10; adım 06 → 06a/06b
- Sonraki adımın kullanacağı: incelemeye verilecek dosya listesi 06b adım dosyasında
- Çalıştır: `cargo test -p serveslot-core --test package_attacks -- --nocapture`
- Ölçüm: 10 arşiv saldırısı + boyut iddiası, çok üye, imzasız, yanlış anahtar, kurcalama, 2 sürüm düşürme reddedildi; reddedilen her pakette slot kökü yazılmadı (results/2026-12-11-x86-paket-saldirilari.json, x86 Xeon konteyner)
- Karar: D-092
- Açık/sorun: yüksek su işareti yok (kaldırıp eski sürüm kurulabilir); B9 durum soketi yalnız Unix

### faz-8/06b-bagimsiz-kod-incelemesi — tamam (a896523)
- Ne var: 4 bağımsız inceleyici (kontrol/bus, SDK, kurulum/daemon, sandbox) → 29 bulgu (6 yüksek); düzeltilen: wire `recv_plain` (Windows'ta eklentiden tanıtıcı alınmaz, akışta fd sınırı), linux `shared_memory_ro` memfd'yi 0 moduna çeker, package `portable_component` (Windows `C:` kaçışı), install `check_component` (ayrılmış sürüm adları)
- Sonraki adımın kullanacağı: results/2026-12-11-guvenlik-incelemesi.json (her bulgu → 06c/06d/06e)
- Çalıştır: `cargo test -p serveslot-proto plain_receiver_refuses_fds` · `cargo test -p serveslot-core --lib readonly_fd`
- Ölçüm: K1 yeniden üretildi (memfd 0777, /proc ile O_RDWR; fchmod 0 sonrası başka uid EACCES), x86 Xeon konteyner
- Karar: D-093; kalan bulgular 06c/06d/06e adımlarına
- Açık/sorun: aynı uid'li eklenti (kullanıcı oturumu, RunAs::Same) memfd modunu geri çevirebilir (06d); 2 yüksek sandbox bulgusu (X1 Unix soket, X2 kök yetenekler) açık

### faz-8/06c-paylasimli-bellek-inceleme-duzeltmeleri — tamam (3f3b3a9)
- Ne var: ring.rs/C/Python yayıncı sınırı `scan(seq)` (min(sonraki kayıt, en düşük imleç)+kapasite; `joins` yalnız ipucu), `EarlyWakes` (8 boş erken uyanma → 5 ms uyku), Python ARM çitleri, C 64-bit boyut + fstat; supervisor `stall_kills` (5 öldürmede Failed)
- Sonraki adımın kullanacağı: testee `ringattack joins-frozen`; `freeze` artık gerçekten katılıyor
- Çalıştır: `cargo test -p serveslot-core --test sdks` (10 saldırı + `stall_guard_gives_up_on_a_reader_that_always_stalls`)
- Ölçüm: joins-frozen ve freeze'de 3 kurban 1500/1500 kayıpsız; freeze saldırganı "held back ... 5 times" ile Failed (x86 konteyner, results/2026-12-11-x86-paylasimli-bellek-duzeltmeleri.json)
- Karar: D-094
- Açık/sorun: ödünç dilim düşman yayıncıda değişebilir (S2) → belgelendi; CI linux/windows/audit yeşil, macOS 4 denemede runner alamadı (GitHub arm64 kapasitesi) → sonraki push doğrular

### faz-8/06d1-seccomp-yetenekler — tamam (935968c)
- Ne var: child.rs `drop_root_capabilities` (kök kalan eklenti: sınır kümesi boş, SECBIT_NOROOT kilitli, capset boş); sandbox.rs aygıt mknod reddi, `needs.net` yoksa soket izin listesi (AF_UNIX, AF_NETLINK); tablolar: fanotify_init, pidfd_getfd, process_madvise, arm socketcall; 06d → 06d1/06d2
- Sonraki adımın kullanacağı: testee `hostile::hardening(pid)`; sandbox.rs `run_args` (BPF yorumlayıcı arg0–2)
- Çalıştır: `cargo test -p serveslot-core --test sandbox` · `sudo python3 scripts/hostile_check.py --bin target/release`
- Ölçüm: hostile_check kök kip 68/68 (x86 Xeon konteyner, results/2026-12-11-x86-guvenlik-06d1.json)
- Karar: D-095
- Açık/sorun: tablo üreteci (scripts/gen_seccomp_tables.py) repoda hiç yoktu; tablolar elle, yerel ABI libc'ye karşı testli

### faz-8/06d2-soket-surec-yol — tamam (c6262d0)
- Ne var: child.rs `Hidden`/`HiddenDir`/`Keep` (net yoksa /run /tmp /var/tmp boş tmpfs, eklenti yolları open_tree+move_mount ile geri), `close_range_cloexec`; supervisor.rs `hidden_dirs`, `check_planted_symlinks`; testee `unix-probe`, hostile `unix_bus`; 06d2 → 06d2/06d3
- Sonraki adımın kullanacağı: `ChildSetup::run(&mut self)` (pre_exec FnMut), `Hidden::new` (fork öncesi ayrılan dilim)
- Çalıştır: `cargo test -p serveslot-core --test sandbox unix_sockets` · `sudo python3 scripts/hostile_check.py [--user] --bin target/release`
- Ölçüm: hostile_check kök 69/69 ve kullanıcı 69/69, unix_bus err2 (x86 Xeon konteyner, results/2026-12-12-x86-guvenlik-06d2*.json)
- Karar: D-096
- Açık/sorun: gizli dizin dışındaki soketler (ev, /var/lib) yol ile hâlâ erişilebilir → SECURITY sınırı

### faz-8/06e-kurulum-daemon-inceleme-duzeltmeleri — tamam (3d9bf5e)
- Ne var: install.rs `check_against_installed`, `lock_slot` (P3, P7); manifest.rs `usable`; package.rs üye özeti yazmadan önce (P6), `extract_checked`; osutil.rs `lock`, `create_temp_beside`, `write_replace` (P8); status.rs `CLIENT_BUDGET`, `MAX_PER_TURN` (P9)
- Sonraki adımın kullanacağı: `osutil::write_replace(path, bytes, mode)`, `install::lock_slot(dir)`
- Çalıştır: `cargo test -p serveslot-core --test package_attacks` · `cargo test -p serveslotd a_slow_client`
- Ölçüm: yavaş durum istemcisi ≤1,5 sn'de kesilir (x86 Xeon konteyner, results/2026-12-12-x86-kurulum-daemon.json)
- Karar: D-098; 06e bölündü, P4/P5/X6 → 06f
- Açık/sorun: yok; ara rapor 3 yazıldı

### faz-8/06d3-surec-kacisi-memfd — tamam (7d6042e)
- Ne var: sandbox.rs seccomp: setsid/setpgid/tkill reddi, `signal_pid` (kill, tgkill, rt_*sigqueueinfo, pidfd_open) çalışma zamanı pid/pgid'ine EPERM (`runtime_ids`); limits.rs `kill_all` (cgroup.kill, çıkışta); testee `setsid`, `kill_parent`; PLUGINS.md sandbox reddi listesi
- Sonraki adımın kullanacağı: `seccomp_filter(allow_net, protect)`
- Çalıştır: `cargo test -p serveslot-core --lib group_escape` · `sudo python3 scripts/hostile_check.py [--user] --bin target/release`
- Ölçüm: hostile_check kök 70/70, kullanıcı 70/70 (x86 Xeon konteyner, results/2026-12-12-x86-guvenlik-06d3*.json)
- Karar: D-097 (X3 kalanı ve K1 aynı uid belgeli sınır)
- Açık/sorun: Landlock ABI < 6'da aynı uid'li süreçlere sinyal (thread id ile çalışma zamanı dahil) ve aynı uid'de ro halkanın yazılabilir açılması → SECURITY sınırı

## Faz 8

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-tehdit-modeli](steps/faz-8/01-tehdit-modeli.md) | tamam | (ece4685) |
| [02-bagimlilik-aciklari](steps/faz-8/02-bagimlilik-aciklari.md) | tamam | (2eebc19) |
| [03a-paylasimli-bellek-saldirilari](steps/faz-8/03a-paylasimli-bellek-saldirilari.md) | tamam | (ba0579b) |
| [03b-paylasimli-bellek-duzeltmeler](steps/faz-8/03b-paylasimli-bellek-duzeltmeler.md) | tamam | (0af6637) |
| [03c-halka-fuzz](steps/faz-8/03c-halka-fuzz.md) | tamam | (949c138) |
| [03d-okuyucu-imlec-sayfalari](steps/faz-8/03d-okuyucu-imlec-sayfalari.md) | tamam | (b111eff) |
| [04-unsafe-denetimi](steps/faz-8/04-unsafe-denetimi.md) | tamam | (ba0dbbc) |
| [05a-paylasimli-bellek-macos-windows](steps/faz-8/05a-paylasimli-bellek-macos-windows.md) | tamam | (b344c37) |
| [05b-macos-windows-saldirgan](steps/faz-8/05b-macos-windows-saldirgan.md) | tamam | (25d9949) |
| [06a-paket-guncelleme-saldirilari](steps/faz-8/06a-paket-guncelleme-saldirilari.md) | tamam | (6276c7e) |
| [06b-bagimsiz-kod-incelemesi](steps/faz-8/06b-bagimsiz-kod-incelemesi.md) | tamam | (a896523) |
| [06c-paylasimli-bellek-inceleme-duzeltmeleri](steps/faz-8/06c-paylasimli-bellek-inceleme-duzeltmeleri.md) | tamam | (3f3b3a9) |
| [06d1-seccomp-yetenekler](steps/faz-8/06d1-seccomp-yetenekler.md) | tamam | (935968c) |
| [06d2-soket-surec-yol](steps/faz-8/06d2-soket-surec-yol.md) | tamam | (c6262d0) |
| [06d3-surec-kacisi-memfd](steps/faz-8/06d3-surec-kacisi-memfd.md) | tamam | (7d6042e) |
| [06e-kurulum-daemon-inceleme-duzeltmeleri](steps/faz-8/06e-kurulum-daemon-inceleme-duzeltmeleri.md) | tamam | (3d9bf5e) |
| [06f-anahtar-kapsami-guncelleme-acl](steps/faz-8/06f-anahtar-kapsami-guncelleme-acl.md) | tamam | (37c0337) |
| [07-faz8-kapisi](steps/faz-8/07-faz8-kapisi.md) | tamam | (77f04e4, e67023e) |

### faz-8/06f-anahtar-kapsami-guncelleme-acl — tamam (37c0337)
- Ne var: sign.rs `Scoped`, `parse_trusted`, `Trust::Scoped`, `keygen_allowing`, `verify(.., name)`; selfupdate.rs `good` dosyası (`read_good`/`write_good`); windows/sandbox.rs `GRANTS_FILE`, `wanted`, `stale`, `revoke_if_allowed`; serveslotd `keygen --allow`
- Sonraki adımın kullanacağı: `sign::verify(sums, sig, trust, name)`, `sign::RUNTIME`
- Çalıştır: `cargo test -p serveslot-core --lib trusted_keys_are_scoped` · `cargo test -p serveslot-core --lib a_version_installed`
- Ölçüm: yok (doğruluk testleri; x86 Xeon konteyner, results/2026-12-12-x86-anahtar-kapsami.json)
- Karar: D-099 (anahtar kapsamı; kapsamsız anahtar çalışma zamanını imzalayamaz)
- Açık/sorun: X6 Windows testleri yalnız CI'da çalışır (yerelde `cargo check --target x86_64-pc-windows-msvc`); inceleme 29/29 kapalı veya belgeli

### faz-8/07-faz8-kapisi — tamam (77f04e4, e67023e)
- Ne var: scripts/gate_faz8.py (6 ölçüt, Faz 7 kapısını çağırır), scripts/collect_evidence.py (commit'in CI artefaktları → gate adları, ci-runs.json); CI saldırı çıktısı `saldiri-*.json` (Linux x86/arm64 hostile işi, macOS, Windows)
- Sonraki adımın kullanacağı: `python3 scripts/collect_evidence.py --sha <commit> --dir <klasör>` → `gate_faz8.py --evidence <klasör>`
- Çalıştır: `python3 scripts/gate_faz8.py --evidence <klasör> --out results/<tarih>-gate-faz8.json`
- Ölçüm: 6/6; 4 platformda 10/10 saldırı; 29/29 bulgu; 2 sa soak RSS 5100→5128 KB x86 (results/2026-12-12-gate-faz8.json, -kapi8-*.json)
- Karar: D-100
- Açık/sorun: Windows `registered_word_wakes_through_its_event` yarışı (testte) düzeltildi; Faz 9 = kopyasız SDK API'si (D-101), adımlar docs/steps/faz-9/
