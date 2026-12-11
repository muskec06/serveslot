# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-8/05a paylaşımlı bellek saldırıları macOS/Windows.
**Rapor sayacı:** 3/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-10 faz-7 faz sonu](reports/2026-12-10-faz-7-faz-sonu.md)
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
| [05a-paylasimli-bellek-macos-windows](steps/faz-8/05a-paylasimli-bellek-macos-windows.md) | bekliyor | |
| [05b-macos-windows-saldirgan](steps/faz-8/05b-macos-windows-saldirgan.md) | bekliyor | |
| [06-paket-saldirilari-inceleme](steps/faz-8/06-paket-saldirilari-inceleme.md) | bekliyor | |
| [07-faz8-kapisi](steps/faz-8/07-faz8-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-8/04-unsafe-denetimi — tamam (ba0dbbc)
- Ne var: scripts/unsafe_audit.py (her `unsafe` + SAFETY/`# Safety` kuralı, `--json`), check.sh `unsafe-audit` aşaması; scripts/sanitize.sh (ASan/TSan, proto+sdk+serveslot testleri), .github/workflows/sanitize.yml (haftalık + elle)
- Sonraki adımın kullanacağı: yeni `unsafe` gerekçesiz eklenirse check kırmızı; ioctl sabitleri `rustix::ioctl::Opcode` tipinde
- Çalıştır: `python3 scripts/unsafe_audit.py --list` · `bash scripts/sanitize.sh thread`
- Ölçüm: 258 unsafe (blok 235, fn 19, impl 4), gerekçesiz 49→0 (results/2026-12-11-x86-unsafe-denetimi.json); ASan ve TSan temiz (results/2026-12-11-x86-asan.json, -tsan.json; x86 Xeon konteyner, nightly)
- Karar: D-089; Miri uygulanmaz (tüm unsafe syscall/mmap sınırında)
- Açık/sorun: C programı testi (iç içe cargo derlemesi) sanitizer altında atlanır; bulgu çıkmadı, davranış değişmedi

### faz-8/03d-okuyucu-imlec-sayfalari — tamam (b111eff)
- Ne var: düzen 2 / protokol 5: layout.rs `CURSOR_PAGE_LEN`, `MAX_CURSORS`=64, wire `MAX_FDS`=68; sdk `TopicFds` + `Publisher::open`/`Subscriber::open`, `cursor_value`; bus.rs `Topic::cursor_page`/`cursor_pages_ro`; control.rs sayfaları Granted ile yollar (v3–4 kayıplı okur); C (`cursors[]`, `ncursors`) ve Python (`_pages`) SDK; gömülü host ve bench
- Sonraki adımın kullanacağı: unsafe noktaları değişmedi; yeni eşleme yalnız `Mapping::new` üzerinden
- Çalıştır: `cargo test -p serveslot-core --test sdks hostile_plugin_on_shared_memory`
- Ölçüm: 9 saldırının 8'inde C/Python/Rust kurbanlar 1500 kaydı kayıpsız, yeniden başlatmasız aldı; lossless verim eski/yeni aynı aralıkta (results/2026-12-11-x86-imlec-sayfalari.json, x86 Xeon 2,1 GHz konteyner)
- Karar: D-088 (D-086'nın imleç sınırı kapandı); bekçi süresi en uzun uyku diliminden (4 s) büyük olmalı
- Açık/sorun: Python SDK bekleyen sayacı atomik değil (05'e yazıldı); saldırı testi yalnız Linux'ta

### faz-8/03c-halka-fuzz — tamam (949c138)
- Ne var: crates/serveslot-core/src/fuzz.rs `ring` (girdi: kayıt boyu/kapasite/lossless/imleç baytı + halka + sinyal sayfası + 11 baytlık adımlar: oku, halka/sinyal sözcüğü yaz, kısa bekle), `ring_seed`, test `ring_seed_delivers_records`; fuzz/fuzz_targets/ring.rs, fuzz/seeds/ring (4 tohum); fuzz.sh ve fuzz.yml matrisine eklendi
- Sonraki adımın kullanacağı: `serveslot_core::fuzz::ring` (03d düzen değişince girdi biçimi güncellenir)
- Çalıştır: `bash scripts/fuzz.sh 1800 ring` (nightly + cargo-fuzz)
- Ölçüm: 30 dk, 9,72 M çalıştırma, bulgu yok, en çok 446 MB (results/2026-12-10-x86-fuzz-ring.json, x86 Xeon 2,1 GHz konteyner)
- Karar: yok; yalnız Unix (Windows okuyucusu 05'te)
- Açık/sorun: C SDK okuyucusu (sdk/c başlığı) fuzz edilmedi, saldırı testinde sınanıyor
