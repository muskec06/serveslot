# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-8/06f anahtar kapsamı, çalışma zamanı denemesi, Windows ACL.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-12 faz-8 ara 3](reports/2026-12-12-faz-8-ara-3.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063), Faz 6 Linux masaüstü (kapı geçti 2026-12-09, D-074), Faz 7 masaüstü akışı (kapı geçti 2026-12-10, D-082)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı (Linux; macOS/Windows paketleri ertelendi) | 10 | tamam |
| 5 | Linux üretim sağlamlığı | 6 | tamam |
| 6 | Linux masaüstü | 8 | tamam |
| 7 | Masaüstü akışı ve gömülü kip uyandırıcıları | 6 | tamam |
| 8 | Güvenlik denetimi ve sertleştirme | 8 | aktif |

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
| [06f-anahtar-kapsami-guncelleme-acl](steps/faz-8/06f-anahtar-kapsami-guncelleme-acl.md) | bekliyor | |
| [07-faz8-kapisi](steps/faz-8/07-faz8-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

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

### faz-8/06d2-soket-surec-yol — tamam (c6262d0)
- Ne var: child.rs `Hidden`/`HiddenDir`/`Keep` (net yoksa /run /tmp /var/tmp boş tmpfs, eklenti yolları open_tree+move_mount ile geri), `close_range_cloexec`; supervisor.rs `hidden_dirs`, `check_planted_symlinks`; testee `unix-probe`, hostile `unix_bus`; 06d2 → 06d2/06d3
- Sonraki adımın kullanacağı: `ChildSetup::run(&mut self)` (pre_exec FnMut), `Hidden::new` (fork öncesi ayrılan dilim)
- Çalıştır: `cargo test -p serveslot-core --test sandbox unix_sockets` · `sudo python3 scripts/hostile_check.py [--user] --bin target/release`
- Ölçüm: hostile_check kök 69/69 ve kullanıcı 69/69, unix_bus err2 (x86 Xeon konteyner, results/2026-12-12-x86-guvenlik-06d2*.json)
- Karar: D-096
- Açık/sorun: gizli dizin dışındaki soketler (ev, /var/lib) yol ile hâlâ erişilebilir → SECURITY sınırı
