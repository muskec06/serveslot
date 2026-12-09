# Faz 6 — eski devir notları

## Faz 6 tablosu (kapı geçti 2026-12-09, D-074)

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-kullanici-oturumu](steps/faz-6/01-kullanici-oturumu.md) | tamam | e2cc3ec |
| [02-kok-olmadan-yalitim](steps/faz-6/02-kok-olmadan-yalitim.md) | tamam | 73d39ca |
| [03a-gomulu-kurma-durum](steps/faz-6/03a-gomulu-kurma-durum.md) | tamam | b24f36b |
| [03b-gomulu-dayaniklilik](steps/faz-6/03b-gomulu-dayaniklilik.md) | tamam | ef41baf |
| [04a-masaustu-uygulama](steps/faz-6/04a-masaustu-uygulama.md) | tamam | 9765ed7 |
| [04b-masaustu-kiyas](steps/faz-6/04b-masaustu-kiyas.md) | tamam | f338a08 |
| [05-bosta-maliyet](steps/faz-6/05-bosta-maliyet.md) | tamam | e8d90c6 |
| [06-faz6-kapisi](steps/faz-6/06-faz6-kapisi.md) | tamam | be1071b |

### faz-6/01-kullanici-oturumu — tamam (e2cc3ec)
- Ne var: crates/serveslotd/src/paths.rs (`Paths::user_from`, `defaults`: root değilse XDG klasörleri); `run [<klasör>]`; packaging/serveslotd-user.service (systemd --user, Type=notify, Delegate=yes); deb/rpm kullanıcı birimi; `supervisor::Config::cgroup_always` (serveslotd'de açık: her eklentiye kendi cgroup'u + pids.max); scripts/user_session_check.py; linux.yml `user-session` işi; INSTALL §5
- Sonraki adımın kullanacağı: `paths::defaults()`, `supervisor::is_root()`, user_session_check.py (yalıtım denetimleri buraya eklenebilir)
- Çalıştır: `sudo python3 scripts/user_session_check.py --bin target/release`
- Ölçüm: 15/15 iki mimaride; hazır olma 121,2 ms / durma 95,2 ms (x86, Xeon 6975P-C), 169,6 / 133,2 ms (arm64); CI run 48095273347; results/2026-12-08-{x86,arm64}-kullanici-oturumu.json
- Karar: D-065 (XDG, birim varsayılan kapalı, yükseltme kullanıcı servislerini yeniden başlatmaz), D-066 (cgroup_always)
- Açık/sorun: root'suz kipte mount ad alanı yok → eklenti /dev görür (faz-6/02); Rlimit kipinde aynı uid için süreç sınırı yok; systemd dışında durunca slot-* cgroup klasörleri silinmez

### faz-6/02-kok-olmadan-yalitim — tamam (73d39ca)
- Ne var: platform/linux/child.rs (`UserNs`: root'suz eklenti kendi kullanıcı ad alanında → özel /dev, boş ağ, ad alanı başına RLIMIT_NPROC; `peer_trusted`: durum soketi ad alanı dışındaki eşe cevap vermez); `Isolation::user_ns`; packaging/apparmor/serveslotd (.deb, Ubuntu 23.10+ kısıtı için `userns`); hostile_check.py `--user` (systemd --user konteynerinde) + `home_file` denemesi; user_session_check'e /dev ve ad alanı denetimi
- Sonraki adımın kullanacağı: `UserNs::probe()` (gömülü kipte de root'suz yalıtım bununla gelir)
- Çalıştır: `sudo python3 scripts/hostile_check.py --user --bin target/release`
- Ölçüm: kullanıcı kipi saldırgan takım 61/61, kullanıcı oturumu 17/17, iki mimaride (x86 EPYC 7763, arm64; çekirdek 7.0); çatal bombası 511'de durdu; CI run 48119829465; results/2026-12-08-{x86,arm64}-guvenlik-kullanici.json
- Karar: D-067
- Açık/sorun: kullanıcı ad alanı kapalı sistemde (ör. AppArmor profili yüklenemeyen eski Ubuntu) uyarıyla ad alanısız çalışır; rpm'de profil yok (Fedora'da kısıt yok)

### faz-6/03a-gomulu-kurma-durum — tamam (b24f36b)
- Ne var: crates/serveslot/src/lib.rs (`Host::install(paket, &Trust)`, `remove`, `status`; ana iş parçacığı yuvaları 1 sn'de bir eşler, `start` önce `install::recover`); ffi.rs (`serveslot_install/remove/status_get`, `serveslot_status`; ABI 1); bus.rs (`Bus::add_missing`, Arc kopyala-yaz: yeni konu çalışırken eklenir); tests/embedded.rs (kur/kaldır, C ABI, uygulama SIGKILL → eklentiler ölür); examples/embedding/app.c; EMBEDDING.md
- Sonraki adımın kullanacağı: `Host::install/remove/status`, `plugins_die_when_the_application_is_killed` deseni (yeniden çalıştırılan test ikilisi)
- Çalıştır: `cargo test -p serveslot --test embedded`
- Ölçüm: yok (işlev adımı); CI run 48146521539 (linux), macos/windows yeşil
- Karar: D-068
- Açık/sorun: cgroup'suz kipte eklentinin torunları uygulama SIGKILL'inde yaşar (EMBEDDING.md'de); soak süreç ölçütü tek örnek yerine medyan (a4d0b94)

### faz-6/03b-gomulu-dayaniklilik — tamam (ef41baf)
- Ne var: crates/serveslot/src/bin/serveslot-demo-soak.rs (gömülü Host; 2 akış × 1000 kayıt/sn, 15 sn'de bir eklenti öldürme, 60 sn'de bir imzalı paket kur/kullan/kaldır); scripts/embedded_soak.py (dışarıdan RSS/fd/thread/süreç/zombi; 13 ölçüt); linux.yml `embedded-soak` işi (root'suz); EMBEDDING.md: yayıncı konu başına bir kez verilir, yeniden kurulumda tutulur
- Sonraki adımın kullanacağı: `serveslot-demo-soak` deseni (yayıncıyı sakla, olayları boşalt)
- Çalıştır: `python3 scripts/embedded_soak.py --duration 1800`
- Ölçüm: 30 dk 13/13 iki mimaride; RSS 4658→4700 KB x86 (Xeon 6973P-C), 3924→3994 KB arm64; 119 öldürme, 30 paket döngüsü, hata 0; durma 22 ms; CI run 48161636977; results/2026-12-08-{x86,arm64}-gomulu-soak.json
- Açık/sorun: süreç ölçütü (soak.py ve gömülü) `medyan(son) ≤ maks(ilk)+1`: yeniden başlatma sayımı 26–28 oynatıyor

### faz-6/04a-masaustu-uygulama — tamam (9765ed7)
- Ne var: examples/desktop/app.py (Tk penceresi, libserveslot C ABI'si ctypes ile; 320×240 gri kare, 30 kare/sn; eklenti başına "Crash" = SIGABRT, şerit + notify-send bildirimi), invert.c (C), posterize.py (Python), zincirin Rust ucu serveslot-demo-relay; scripts/desktop_demo_check.py (Xvfb, 9 ölçüt); linux.yml `desktop-demo`; EMBEDDING.md "Desktop demo"
- Sonraki adımın kullanacağı: aynı zincir ve kayıt düzeni (16 bayt başlık seq|zaman + 76800 piksel) soket eşine taşınır
- Çalıştır: `python3 scripts/desktop_demo_check.py`
- Ölçüm: 9/9 iki mimaride; 30 sn'de 3 çökme, kayıp 13 kare, geri dönüş 0,16–0,20 sn, 28,1 kare/sn x86 (Xeon 6975P-C), 28,7 arm64; CI run 48171631532; results/2026-12-08-{x86,arm64}-masaustu.json
- Karar: D-069 (Python + Tk)
- Açık/sorun: Rust eklentisi dışarıdan SIGSEGV'i yutar (std yığın taşması işleyicisi) → çökme SIGABRT ile

### faz-6/04b-masaustu-kiyas — tamam (f338a08)
- Ne var: examples/desktop/chain.py (ortak C ABI + slot yazımı), filtrelerde `--stdio` kipi (u32 uzunluk + kayıt); scripts/desktop_bench.py (aynı sürücü/kare/hız, paylaşımlı bellek vs socketpair; 5 yapılandırma); linux.yml desktop-demo'da kıyas adımı; README "Desktop demo"
- Çalıştır: `python3 scripts/desktop_bench.py --seconds 15`
- Ölçüm: 30–60 kare/sn'de iki yol eşit (medyan gecikme 1080p 4,2–5,0 ms); p99 çoğunlukla bellekte düşük, kare başına CPU arm64'te ≤%18 az, x86'da ±%5; 1000 istekte soket 405/sn, bellek 318–331/sn (kayıplı halka önceki aşamanın işini boşa harcatır); x86 Xeon 6975P-C, arm64; CI run 48183598953; results/2026-12-08-{x86,arm64}-masaustu-kiyas.json
- Karar: D-070
- Açık/sorun: aşırı yükte kayıplı konu israf eder → gerekirse lossless konu (geri basınç) seçeneği örnekte denenebilir

### faz-6/05-bosta-maliyet — tamam (e8d90c6, düzeltme e502779)
- Ne var: serveslotd ana döngüsü olaylarla uyanır (lib.rs `wake::Wake`: SIGCHLD/SIGTERM/SIGINT öz-borusu + durum soketi poll'u, en çok `IDLE_MAX` 1 sn); `Supervisor::next_wakeup(soon)` (geri çekilme, kararlılık süresi, toplanan grup; Linux dışında hep yakın); `ControlSocket::fd`; scripts/idle_cost.py (10 boşta eklenti, uyanma/CPU/RSS + 20 sn SIGSTOP/SIGCONT); linux.yml `idle-cost` (kullanıcı + sistem)
- Çalıştır: `python3 scripts/idle_cost.py` (root ile sistem kipi)
- Ölçüm: serveslotd boşta 19,9 → 1,0 uyanma/sn (önceki sürüm, root, yerel kapsayıcı), CPU %0,017, RSS 3744–3816 KB x86 (Xeon 6975P-C), 3248–3252 KB arm64; eklenti uyanması 0; duraklatma sonrası yeniden başlatma yok; 4/4 koşu 7/7; CI run 48251206902; results/2026-12-09-{x86,arm64}-bosta-{kullanici,sistem}.json
- Karar: D-071 (bütçeler)
- Ek: gömülü `Host` de pidfd + istek borusu ile bekler (`platform::child::Waker`, D-072): boşta 193,6 → 1,0 uyanma/sn, CPU %0,85 → %0,05 (root, yerel kapsayıcı); `idle_cost.py --embedded`
- Açık/sorun: macOS/Windows gömülü kip 5 ms yoklamada; gerçek askıya alma (BOOTTIME) donanım ister, SIGSTOP benzetimi yapıldı

### faz-6/06-faz6-kapisi — tamam (be1071b)
- Ne var: scripts/gate_faz6.py (6 ölçüt, Faz 5 kapısını aynı kanıtla çalıştırır); embedded_soak.py `--churn` (20 ms'de bir paket kur/kaldır, RSS düzleşmeli); gömülü `Host` sync cevabını durum güncellendikten sonra verir (install/remove bayat durum yarışı; 20 döngülü test)
- Çalıştır: `python3 scripts/gate_faz6.py --evidence <CI artefakt klasörü> --out results/<tarih>-gate-faz6.json`
- Ölçüm: 6/6 iki mimaride, CI run 48291343519 (be1071b) + fuzz 48254053038 ve rc.3 taslağı 48254056454 (abe3471, çekirdek aynı); gömülü 2 sa 478 öldürme, 120 paket döngüsü, hata 0; churn ~11 bin döngüde RSS +8/+16 KB; results/2026-12-09-gate-faz6.json, results/2026-12-09-*-kapi6-*.json
- Karar: D-073 (gömülü RSS ölçütü + churn), D-074 (kapı geçti)
- Açık/sorun: ilk 2 saatlik koşu yarışı yakaladı (10 ve 30 dk koşular yakalamamıştı); macOS/Windows gömülü kip yoklamada
