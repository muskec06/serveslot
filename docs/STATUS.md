# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-8/06 paket saldırıları + kod incelemesi.
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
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
| [06-paket-saldirilari-inceleme](steps/faz-8/06-paket-saldirilari-inceleme.md) | bekliyor | |
| [07-faz8-kapisi](steps/faz-8/07-faz8-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-8/05b-macos-windows-saldirgan — tamam (25d9949)
- Ne var: testee `hostile` (macOS/Windows: `hostile_desktop::run`) ve taşınabilir `victim`; sandbox.rs `hostile_plugin_is_contained`, `fork_bomb_stays_inside_its_plugin`; Windows limits.rs `job_limits` (ActiveProcessLimit), macOS limits.rs `group_size` + `enforce` süreç sayımı; SECURITY.md "macOS and Windows"
- Sonraki adımın kullanacağı: yok (paket saldırıları platformdan bağımsız)
- Çalıştır: `cargo test -p serveslot-core --test sandbox` (macOS/Windows)
- Ölçüm: 11 (macOS) / 10 (Windows) saldırının hepsi reddedildi, yalnız macOS görev bilgisi okunuyor; çatal bombası Windows'ta 31 çocukta durdu, macOS'ta öldürüldü (results/2026-12-11-macos-windows-saldirgan.json, macos-15 arm64 ve windows-2025 x86 CI)
- Karar: D-091
- Açık/sorun: macOS'ta süreç grubundan çıkan çocuk sayılmaz; sınır tick başına (SECURITY.md)

### faz-8/05a-paylasimli-bellek-macos-windows — tamam (b344c37)
- Ne var: testee `ringattack` SDK `Mapping` ile (Unix + Windows, Windows'ta notify olayı kaydı); sdks.rs `hostile_plugin_on_shared_memory` tüm platformlarda; Python `_add` (atomik bekleyen sayacı); adım 05 → 05a/05b
- Sonraki adımın kullanacağı: testee yoklama kipleri (`fs-probe`, `net-probe`, `sys-probe`) macOS/Windows'ta da derleniyor
- Çalıştır: `cargo test -p serveslot-core --test sdks hostile_plugin_on_shared_memory`
- Ölçüm: 9 saldırının 8'inde üç kurban kayıpsız, yeniden başlatmasız: Linux (x86 Xeon konteyner), macOS-15 arm64 ve Windows-2025 x86 CI; Python sayacı düz 24–36 bin kayıp güncelleme → atomik 0 (results/2026-12-11-x86-python-bekleyen-sayac.json)
- Karar: D-090; ara rapor docs/reports/2026-12-11-faz-8-ara.md
- Açık/sorun: Windows'ta Python sayacı düz (≤2 ms gecikme, THREAT_MODEL B6)

### faz-8/04-unsafe-denetimi — tamam (ba0dbbc)
- Ne var: scripts/unsafe_audit.py (her `unsafe` + SAFETY/`# Safety` kuralı, `--json`), check.sh `unsafe-audit` aşaması; scripts/sanitize.sh (ASan/TSan, proto+sdk+serveslot testleri), .github/workflows/sanitize.yml (haftalık + elle)
- Sonraki adımın kullanacağı: yeni `unsafe` gerekçesiz eklenirse check kırmızı; ioctl sabitleri `rustix::ioctl::Opcode` tipinde
- Çalıştır: `python3 scripts/unsafe_audit.py --list` · `bash scripts/sanitize.sh thread`
- Ölçüm: 258 unsafe (blok 235, fn 19, impl 4), gerekçesiz 49→0 (results/2026-12-11-x86-unsafe-denetimi.json); ASan ve TSan temiz (results/2026-12-11-x86-asan.json, -tsan.json; x86 Xeon konteyner, nightly)
- Karar: D-089; Miri uygulanmaz (tüm unsafe syscall/mmap sınırında)
- Açık/sorun: C programı testi (iç içe cargo derlemesi) sanitizer altında atlanır; bulgu çıkmadı, davranış değişmedi
