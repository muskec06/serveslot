# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-6/04a Örnek masaüstü uygulaması.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-08 faz-6 ara](reports/2026-12-08-faz-6-ara.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı (Linux; macOS/Windows paketleri ertelendi) | 10 | tamam |
| 5 | Linux üretim sağlamlığı | 6 | tamam |
| 6 | Linux masaüstü | 6 | aktif |

## Faz 6


| Adım | Durum | Commit |
| --- | --- | --- |
| [01-kullanici-oturumu](steps/faz-6/01-kullanici-oturumu.md) | tamam | e2cc3ec |
| [02-kok-olmadan-yalitim](steps/faz-6/02-kok-olmadan-yalitim.md) | tamam | 73d39ca |
| [03a-gomulu-kurma-durum](steps/faz-6/03a-gomulu-kurma-durum.md) | tamam | b24f36b |
| [03b-gomulu-dayaniklilik](steps/faz-6/03b-gomulu-dayaniklilik.md) | tamam | ef41baf |
| [04a-masaustu-uygulama](steps/faz-6/04a-masaustu-uygulama.md) | bekliyor | |
| [04b-masaustu-kiyas](steps/faz-6/04b-masaustu-kiyas.md) | bekliyor | |
| [05-bosta-maliyet](steps/faz-6/05-bosta-maliyet.md) | bekliyor | |
| [06-faz6-kapisi](steps/faz-6/06-faz6-kapisi.md) | bekliyor | |
## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-6/03b-gomulu-dayaniklilik — tamam (ef41baf)
- Ne var: crates/serveslot/src/bin/serveslot-demo-soak.rs (gömülü Host; 2 akış × 1000 kayıt/sn, 15 sn'de bir eklenti öldürme, 60 sn'de bir imzalı paket kur/kullan/kaldır); scripts/embedded_soak.py (dışarıdan RSS/fd/thread/süreç/zombi; 13 ölçüt); linux.yml `embedded-soak` işi (root'suz); EMBEDDING.md: yayıncı konu başına bir kez verilir, yeniden kurulumda tutulur
- Sonraki adımın kullanacağı: `serveslot-demo-soak` deseni (yayıncıyı sakla, olayları boşalt)
- Çalıştır: `python3 scripts/embedded_soak.py --duration 1800`
- Ölçüm: 30 dk 13/13 iki mimaride; RSS 4658→4700 KB x86 (Xeon 6973P-C), 3924→3994 KB arm64; 119 öldürme, 30 paket döngüsü, hata 0; durma 22 ms; CI run 48161636977; results/2026-12-08-{x86,arm64}-gomulu-soak.json
- Açık/sorun: süreç ölçütü (soak.py ve gömülü) `medyan(son) ≤ maks(ilk)+1`: yeniden başlatma sayımı 26–28 oynatıyor

### faz-6/03a-gomulu-kurma-durum — tamam (b24f36b)
- Ne var: crates/serveslot/src/lib.rs (`Host::install(paket, &Trust)`, `remove`, `status`; ana iş parçacığı yuvaları 1 sn'de bir eşler, `start` önce `install::recover`); ffi.rs (`serveslot_install/remove/status_get`, `serveslot_status`; ABI 1); bus.rs (`Bus::add_missing`, Arc kopyala-yaz: yeni konu çalışırken eklenir); tests/embedded.rs (kur/kaldır, C ABI, uygulama SIGKILL → eklentiler ölür); examples/embedding/app.c; EMBEDDING.md
- Sonraki adımın kullanacağı: `Host::install/remove/status`, `plugins_die_when_the_application_is_killed` deseni (yeniden çalıştırılan test ikilisi)
- Çalıştır: `cargo test -p serveslot --test embedded`
- Ölçüm: yok (işlev adımı); CI run 48146521539 (linux), macos/windows yeşil
- Karar: D-068
- Açık/sorun: cgroup'suz kipte eklentinin torunları uygulama SIGKILL'inde yaşar (EMBEDDING.md'de); soak süreç ölçütü tek örnek yerine medyan (a4d0b94)

### faz-6/02-kok-olmadan-yalitim — tamam (73d39ca)
- Ne var: platform/linux/child.rs (`UserNs`: root'suz eklenti kendi kullanıcı ad alanında → özel /dev, boş ağ, ad alanı başına RLIMIT_NPROC; `peer_trusted`: durum soketi ad alanı dışındaki eşe cevap vermez); `Isolation::user_ns`; packaging/apparmor/serveslotd (.deb, Ubuntu 23.10+ kısıtı için `userns`); hostile_check.py `--user` (systemd --user konteynerinde) + `home_file` denemesi; user_session_check'e /dev ve ad alanı denetimi
- Sonraki adımın kullanacağı: `UserNs::probe()` (gömülü kipte de root'suz yalıtım bununla gelir)
- Çalıştır: `sudo python3 scripts/hostile_check.py --user --bin target/release`
- Ölçüm: kullanıcı kipi saldırgan takım 61/61, kullanıcı oturumu 17/17, iki mimaride (x86 EPYC 7763, arm64; çekirdek 7.0); çatal bombası 511'de durdu; CI run 48119829465; results/2026-12-08-{x86,arm64}-guvenlik-kullanici.json
- Karar: D-067
- Açık/sorun: kullanıcı ad alanı kapalı sistemde (ör. AppArmor profili yüklenemeyen eski Ubuntu) uyarıyla ad alanısız çalışır; rpm'de profil yok (Fedora'da kısıt yok)
