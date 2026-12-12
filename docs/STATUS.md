# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-9/04 Python SDK ödünç API'si.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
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
| 9 | Kopyasız SDK API'si | 8 | aktif |

## Faz 9

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-olcum-tabani](steps/faz-9/01-olcum-tabani.md) | tamam | (76ca313, 156eff7) |
| [02-rust-odunc-api](steps/faz-9/02-rust-odunc-api.md) | tamam | (c706f40, f53d7a9) |
| [02b-intel-1mb-yerinde](steps/faz-9/02b-intel-1mb-yerinde.md) | tamam | (6180ac0, e78119e) |
| [03-c-odunc-api](steps/faz-9/03-c-odunc-api.md) | tamam | (f1f66d3, a4ca004, a04c17e) |
| [04-python-odunc-api](steps/faz-9/04-python-odunc-api.md) | bekliyor | |
| [05-gomulu-host-odunc](steps/faz-9/05-gomulu-host-odunc.md) | bekliyor | |
| [06-zincir-ve-kiyas](steps/faz-9/06-zincir-ve-kiyas.md) | bekliyor | |
| [07-faz9-kapisi](steps/faz-9/07-faz9-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

- Intel'de 1 MB yerinde okumayı hızlandırmak için `commit`te `cldemote` (yayıncı CPU ~3×) ve `borrow`da kaydın tamamına `prefetcht1` (kazanç yok, 2 MB'ta kötü) alınmadı (results/2026-12-12-x86-xeon-yerel-1mb-vektor.json)

## Devir notları (son 3)

### faz-9/03-c-odunc-api — tamam (f1f66d3, a4ca004, a04c17e)
- Ne var: serveslot_plugin.h `ssp_send_begin/commit/abort`, `ssp_recv_begin/end` (`ssp__next`, `ssp__intact`, `ssp__advance`, `ssp__await`); ssp_topic `lent`/`lent_len`/`lent_at`; counter.c `lend-pub`/`lend`; sdks.rs `c_borrow_api_writes_and_reads_in_place`, saldırı kurbanı `c-lend`; zc.c `inplace`, bench `c-inplace` (-O3, `SERVESLOT_ZC_CFLAGS`)
- Sonraki adımın kullanacağı: aynı halka adımları Python'da (`begin`→ yuva, `end`→ damga kontrolü); bench oranları `c_inplace_vs_*`
- Çalıştır: `cargo test -p serveslot-core --test sdks c_borrow` · `python3 scripts/zero_copy_bench.py --paths c-copy,c-inplace --repeat 3`
- Ölçüm (CI, 3 tekrar): C ödünç/kopya EPYC 9V45 1,60× / CPU 0,54 (1 MB), 1,71× / 0,47 (4 MB); arm64 1,77× / 0,53, 1,69× / 0,51; Xeon 6975P 0,83× (1 MB, D-104) 2,57× (4 MB) (results/2026-12-12-*-c-odunc*.json); saldırı 10/10 beklenen (results/2026-12-12-x86-saldiri-c-odunc.jsonl)
- Karar: D-105
- Açık/sorun: Windows CI testleri yeşil (f1f66d3); C/soket 1 MB EPYC 2,81× (<3×, 06'da); Intel'de C v3 ölçülmedi

### faz-9/02b-intel-1mb-yerinde — tamam (6180ac0, e78119e)
- Ne var: zero_copy_bench.py `--repeat` (vaka başına ortanca koşu, `runs_mb_per_s`), `--paths`; zero_copy.rs `SERVESLOT_ZC_PATHS`; linux.yml zero-copy 3 tekrar + x86-64-v3 adımı (`kopyasiz-x86-v3.json`); PLUGINS.md yerinde okuma notu
- Sonraki adımın kullanacağı: `python3 scripts/zero_copy_bench.py --repeat 3 --paths rust-copy,c-inplace`
- Çalıştır: `python3 scripts/zero_copy_bench.py --sizes 1048576 --paths rust-copy,rust-loan --repeat 5`
- Ölçüm: CI EPYC 7763 loan/copy 1,84× (1 MB) 1,83× (4 MB), v3 2,18×/1,87×; arm64 1,74×/1,83× (3 tekrar, results/2026-12-12-*-odunc-api-{r3,v3}.json); yerel Xeon 1 MB temel derleme 1,04×, native 1,47× (5 tekrar, results/2026-12-12-x86-xeon-yerel-1mb-vektor.json)
- Karar: D-104 (Intel 1 MB hedefi vektörleşen okuyucuyla; neden: kayıt yazarın L2'sinde, okuyucu döngüsünün eşzamanlı yükü belirler)
- Açık/sorun: CI x86 makinesi rastgele (Xeon 6975P'de tek koşu 0,80×, tekrarlı ölçülmedi); yerel konteyner tek koşuda %40'a varan oynama

### faz-9/02-rust-odunc-api — tamam (c706f40, f53d7a9)
- Ne var: ring.rs `Publisher::loan` → `Loan` (`DerefMut`, `seq`, `commit`), `Subscriber::borrow`/`borrow_timeout` → `Borrowed` (`Deref`, `intact`, düşünce ilerler); map.rs `bytes`/`bytes_mut`; `send_with` ve lossless `recv_with` bunların üstünde; testee `zc` `loan` kipi, bench `rust-loan`
- Sonraki adımın kullanacağı: `p.loan(len)?` + `commit()`, `s.borrow_timeout(t)`; bench oranları `loan_vs_{copy,inplace,socket}_*`
- Çalıştır: `cargo test -p serveslot-sdk --lib ring` · `python3 scripts/zero_copy_bench.py`
- Ölçüm (CI): loan/inplace 0,98–1,14×; loan/copy arm64 1,61× (1 MB), 1,82× (4 MB); Xeon 6975P-C 2,66× (4 MB) ama 0,80× (1 MB, inplace de 0,76×) (results/2026-12-12-{x86-xeon6975p,arm64}-odunc-api.json)
- Karar: D-103
- Açık/sorun: Intel 1 MB hedefi tutmadı (yerinde yolun kendisi; API değil) → 02b; CI x86 makinesi değişken (01 EPYC, 02 Xeon)
