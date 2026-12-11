# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-8/06c paylaşımlı bellek inceleme düzeltmeleri.
**Rapor sayacı:** 3/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-11 faz-8 ara](reports/2026-12-11-faz-8-ara.md)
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
| 8 | Güvenlik denetimi ve sertleştirme | 7 | aktif |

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
| [06c-paylasimli-bellek-inceleme-duzeltmeleri](steps/faz-8/06c-paylasimli-bellek-inceleme-duzeltmeleri.md) | bekliyor | |
| [06d-linux-sandbox-sertlestirme](steps/faz-8/06d-linux-sandbox-sertlestirme.md) | bekliyor | |
| [06e-kurulum-daemon-inceleme-duzeltmeleri](steps/faz-8/06e-kurulum-daemon-inceleme-duzeltmeleri.md) | bekliyor | |
| [07-faz8-kapisi](steps/faz-8/07-faz8-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-8/06b-bagimsiz-kod-incelemesi — tamam (a896523)
- Ne var: 4 bağımsız inceleyici (kontrol/bus, SDK, kurulum/daemon, sandbox) → 29 bulgu (6 yüksek); düzeltilen: wire `recv_plain` (Windows'ta eklentiden tanıtıcı alınmaz, akışta fd sınırı), linux `shared_memory_ro` memfd'yi 0 moduna çeker, package `portable_component` (Windows `C:` kaçışı), install `check_component` (ayrılmış sürüm adları)
- Sonraki adımın kullanacağı: results/2026-12-11-guvenlik-incelemesi.json (her bulgu → 06c/06d/06e)
- Çalıştır: `cargo test -p serveslot-proto plain_receiver_refuses_fds` · `cargo test -p serveslot-core --lib readonly_fd`
- Ölçüm: K1 yeniden üretildi (memfd 0777, /proc ile O_RDWR; fchmod 0 sonrası başka uid EACCES), x86 Xeon konteyner
- Karar: D-093; kalan bulgular 06c/06d/06e adımlarına
- Açık/sorun: aynı uid'li eklenti (kullanıcı oturumu, RunAs::Same) memfd modunu geri çevirebilir (06d); 2 yüksek sandbox bulgusu (X1 Unix soket, X2 kök yetenekler) açık

### faz-8/06a-paket-guncelleme-saldirilari — tamam (6276c7e)
- Ne var: install.rs `version_cmp`, `Policy`, `install_with` (eski sürümü reddeder); package.rs `MAX_MANIFEST`/`MAX_SUMS` başlıkta denetlenir; serveslotd `install --allow-downgrade`; tests/package_attacks.rs (3 test); SECURITY.md "Slots folder", THREAT_MODEL B7–B10; adım 06 → 06a/06b
- Sonraki adımın kullanacağı: incelemeye verilecek dosya listesi 06b adım dosyasında
- Çalıştır: `cargo test -p serveslot-core --test package_attacks -- --nocapture`
- Ölçüm: 10 arşiv saldırısı + boyut iddiası, çok üye, imzasız, yanlış anahtar, kurcalama, 2 sürüm düşürme reddedildi; reddedilen her pakette slot kökü yazılmadı (results/2026-12-11-x86-paket-saldirilari.json, x86 Xeon konteyner)
- Karar: D-092
- Açık/sorun: yüksek su işareti yok (kaldırıp eski sürüm kurulabilir); B9 durum soketi yalnız Unix

### faz-8/05b-macos-windows-saldirgan — tamam (25d9949)
- Ne var: testee `hostile` (macOS/Windows: `hostile_desktop::run`) ve taşınabilir `victim`; sandbox.rs `hostile_plugin_is_contained`, `fork_bomb_stays_inside_its_plugin`; Windows limits.rs `job_limits` (ActiveProcessLimit), macOS limits.rs `group_size` + `enforce` süreç sayımı; SECURITY.md "macOS and Windows"
- Sonraki adımın kullanacağı: yok (paket saldırıları platformdan bağımsız)
- Çalıştır: `cargo test -p serveslot-core --test sandbox` (macOS/Windows)
- Ölçüm: 11 (macOS) / 10 (Windows) saldırının hepsi reddedildi, yalnız macOS görev bilgisi okunuyor; çatal bombası Windows'ta 31 çocukta durdu, macOS'ta öldürüldü (results/2026-12-11-macos-windows-saldirgan.json, macos-15 arm64 ve windows-2025 x86 CI)
- Karar: D-091
- Açık/sorun: macOS'ta süreç grubundan çıkan çocuk sayılmaz; sınır tick başına (SECURITY.md)
