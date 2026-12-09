# Faz 6 — eski devir notları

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
