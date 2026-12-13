# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-9/06b Büyük kayıtta rakip kıyası.
**Rapor sayacı:** 3/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-12 faz-9 ara](reports/2026-12-12-faz-9-ara.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056), Faz 5 Linux (kapı geçti 2026-12-08, D-063), Faz 6 Linux masaüstü (kapı geçti 2026-12-09, D-074), Faz 7 masaüstü akışı (kapı geçti 2026-12-10, D-082), Faz 8 güvenlik (kapı geçti 2026-12-12, D-100)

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
| 8 | Güvenlik denetimi ve sertleştirme | 22 | tamam |
| 9 | Kopyasız SDK API'si | 9 | aktif |

## Faz 9

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-olcum-tabani](steps/faz-9/01-olcum-tabani.md) | tamam | (76ca313, 156eff7) |
| [02-rust-odunc-api](steps/faz-9/02-rust-odunc-api.md) | tamam | (c706f40, f53d7a9) |
| [02b-intel-1mb-yerinde](steps/faz-9/02b-intel-1mb-yerinde.md) | tamam | (6180ac0, e78119e) |
| [03-c-odunc-api](steps/faz-9/03-c-odunc-api.md) | tamam | (f1f66d3, a4ca004, a04c17e) |
| [04-python-odunc-api](steps/faz-9/04-python-odunc-api.md) | tamam | (428a3da, 6c9ff63) |
| [05-gomulu-host-odunc](steps/faz-9/05-gomulu-host-odunc.md) | tamam | (b31d460, ae29f69) |
| [06a-kopyasiz-zincir](steps/faz-9/06a-kopyasiz-zincir.md) | tamam | (9e17b4d, 0a94329) |
| [06b-buyuk-kayit-kiyas](steps/faz-9/06b-buyuk-kayit-kiyas.md) | bekliyor | |
| [07-faz9-kapisi](steps/faz-9/07-faz9-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

- Intel'de 1 MB yerinde okumayı hızlandırmak için `commit`te `cldemote` (yayıncı CPU ~3×) ve `borrow`da kaydın tamamına `prefetcht1` (kazanç yok, 2 MB'ta kötü) alınmadı (results/2026-12-12-x86-xeon-yerel-1mb-vektor.json)

## Devir notları (son 3)

### faz-9/06a-kopyasiz-zincir — tamam (9e17b4d, 0a94329)
- Ne var: invert.c `invert_to` + `ssp_recv_begin`/`ssp_send_begin` (yırtık kare `ssp_send_abort`), posterize.py `borrow`/`loan` (translate için bir okuma kopyası kalır), chain.py C ABI ödünç bağları, desktop_bench.py sürücüsü kareyi yuvaya yazar ve yalnız başlığı okur (soket yolu aynı); adım 06 → 06a/06b
- Sonraki adımın kullanacağı: `python3 scripts/desktop_bench.py --bin target/release`; 06b için zero_copy_bench.py ve serveslot-bench
- Çalıştır: `python3 scripts/desktop_bench.py --bin target/release --seconds 15 --out <dosya>`
- Ölçüm (CI, 1080p aşırı yük, kayıpsız/soket): Xeon 6975P 736/578 kare/sn (1,27×), CPU 2,55/4,75 ms/kare; EPYC 9V74 684/662 (1,03×), CPU 2,41/4,01; arm64 999/586 (1,71×, sürücü 1000/sn sınırında), CPU 2,04/4,26; 0 kayıp; gate_faz7 ölçütü üçünde geçer (results/2026-12-13-{x86-xeon6975p,x86-epyc9v74,arm64}-kopyasiz-zincir.json)
- Karar: D-108
- Açık/sorun: aşırı yükte kayıpsız gecikme p50 20,8–24,1 ms (soket 4,5–5,4): kareler halkalarda bekler; AMD'de verim üstünlüğü küçük (Python aşaması translate kopyası); EPYC 7763 örneği yok (CI makinesi rastgele)

### faz-9/05-gomulu-host-odunc — tamam (b31d460, ae29f69)
- Ne var: ring.rs bölünmüş ödünç `Publisher::begin_loan/commit_loan/abort_loan`, `Subscriber::begin_borrow/end_borrow` (açık ödünç tipte tutulur; açıkken `send`/`loan` hata); ffi.rs + serveslot.h `serveslot_publish_begin/commit/abort`, `serveslot_recv_begin/end`; host `Loan`/`Borrowed` dışa açar; demo relay ödünçle okur/yazar (yırtık kare yayınlanmaz); EMBEDDING.md
- Sonraki adımın kullanacağı: kopyasız zincir uygulama→relay→uygulama (`application_and_plugin_move_big_records_by_loan` düzeni), C ABI begin/end
- Çalıştır: `cargo test -p serveslot --test embedded by_loan`
- Ölçüm: yok (doğruluk; 1 MiB kayıt, kayıpsız, Rust ve C ABI; yerel x86 + CI macOS/Windows testleri yeşil)
- Karar: D-107
- Açık/sorun: demo relay artık kopyasız: Faz 6/7 masaüstü ölçümleri bir sonraki koşuda değişebilir (06'da yeniden ölçülecek)

### faz-9/04-python-odunc-api — tamam (428a3da, 6c9ff63)
- Ne var: serveslot_plugin.py `Topic.loan(n)` → `_Loan` (yazılabilir memoryview, temiz çıkışta yayın), `Topic.borrow(timeout)` → `_Borrow` (salt okunur memoryview, çıkışta `release` + ilerleme), `Topic.intact()`; ortak `_begin`/`_commit`/`_next`/`_advance`/`_await`/`_view` (Windows: `PyMemoryView_FromMemory`); counter.py `lend-pub`/`lend`; sdks.rs `borrow_apis_write_and_read_in_place` (C+Python), saldırı kurbanı `py-lend`; bench `python-inplace`
- Sonraki adımın kullanacağı: halka adımları (begin/commit, next/intact/advance) her SDK'da aynı; bench `--paths`
- Çalıştır: `cargo test -p serveslot-core --test sdks borrow_apis`
- Ölçüm (CI, 3 tekrar): Python ödünç/kopya CPU EPYC 7763 0,34 (1 MB) 0,20 (4 MB), arm64 0,33 / 0,29; kayıt/sn 367 bin / 300 bin (x86), 123 bin (arm64); MB/sn oranı (6,7–93×) adlık: Python yolu baytlara dokunmaz (results/2026-12-13-{x86-epyc7763,arm64}-py-odunc.json); saldırı 10/10 beklenen (results/2026-12-13-x86-saldiri-py-odunc.jsonl)
- Karar: D-106
- Açık/sorun: macOS ve Windows testleri yeşil (428a3da); Python ödünç/soket MB/sn kıyası adil değil (06'da baytlara dokunan yük gerekir)
