# Faz 9 eski devir notları

### faz-9/01-olcum-tabani — tamam (76ca313, 156eff7)
- Ne var: scripts/zero_copy_bench.py → crates/serveslot-core/tests/zero_copy.rs (`#[ignore]`, Linux); testee `zc` (pub/sub copy|inplace, sockpub/socksub); tests/bench/zc.c, zc.py; linux.yml `zero-copy` işi (x86, arm64)
- Sonraki adımın kullanacağı: zero_copy.rs `cases` dizisine yeni yol (`rust-loan`, `c-inplace`, `python-inplace`) eklenir; `result()` JSON biçimi
- Çalıştır: `python3 scripts/zero_copy_bench.py --out results/<tarih>-<mimari>-kopyasiz-taban.json`
- Ölçüm: EPYC 7763 / arm64 CI: Rust yerinde/kopyalı 2,05–2,31× / 1,59–1,76× verim, CPU 0,32–0,49× / 0,45–0,64×; yerinde/soket 3,76–7,54× / 3,53–4,40× (results/2026-12-12-{x86-epyc7763,arm64}-kopyasiz-taban.json)
- Karar: D-102 (hedefler 02–06'da)
- Açık/sorun: tek koşu; CPU süreç ömrü boyunca 10 ms tıkla (başlangıç ve 1,5 sn bekleme dahil); 76ca313'te arm64 10 dk soak'ta iki kayıplı abone 31 ve 21 kayıt kaybetti (ilk kez), yeniden koşu yeşil → izlenecek

### faz-9/02-rust-odunc-api — tamam (c706f40, f53d7a9)
- Ne var: ring.rs `Publisher::loan` → `Loan` (`DerefMut`, `seq`, `commit`), `Subscriber::borrow`/`borrow_timeout` → `Borrowed` (`Deref`, `intact`, düşünce ilerler); map.rs `bytes`/`bytes_mut`; `send_with` ve lossless `recv_with` bunların üstünde; testee `zc` `loan` kipi, bench `rust-loan`
- Sonraki adımın kullanacağı: `p.loan(len)?` + `commit()`, `s.borrow_timeout(t)`; bench oranları `loan_vs_{copy,inplace,socket}_*`
- Çalıştır: `cargo test -p serveslot-sdk --lib ring` · `python3 scripts/zero_copy_bench.py`
- Ölçüm (CI): loan/inplace 0,98–1,14×; loan/copy arm64 1,61× (1 MB), 1,82× (4 MB); Xeon 6975P-C 2,66× (4 MB) ama 0,80× (1 MB, inplace de 0,76×) (results/2026-12-12-{x86-xeon6975p,arm64}-odunc-api.json)
- Karar: D-103
- Açık/sorun: Intel 1 MB hedefi tutmadı (yerinde yolun kendisi; API değil) → 02b; CI x86 makinesi değişken (01 EPYC, 02 Xeon)

### faz-9/02b-intel-1mb-yerinde — tamam (6180ac0, e78119e)
- Ne var: zero_copy_bench.py `--repeat` (vaka başına ortanca koşu, `runs_mb_per_s`), `--paths`; zero_copy.rs `SERVESLOT_ZC_PATHS`; linux.yml zero-copy 3 tekrar + x86-64-v3 adımı (`kopyasiz-x86-v3.json`); PLUGINS.md yerinde okuma notu
- Sonraki adımın kullanacağı: `python3 scripts/zero_copy_bench.py --repeat 3 --paths rust-copy,c-inplace`
- Çalıştır: `python3 scripts/zero_copy_bench.py --sizes 1048576 --paths rust-copy,rust-loan --repeat 5`
- Ölçüm: CI EPYC 7763 loan/copy 1,84× (1 MB) 1,83× (4 MB), v3 2,18×/1,87×; arm64 1,74×/1,83× (3 tekrar, results/2026-12-12-*-odunc-api-{r3,v3}.json); yerel Xeon 1 MB temel derleme 1,04×, native 1,47× (5 tekrar, results/2026-12-12-x86-xeon-yerel-1mb-vektor.json)
- Karar: D-104 (Intel 1 MB hedefi vektörleşen okuyucuyla; neden: kayıt yazarın L2'sinde, okuyucu döngüsünün eşzamanlı yükü belirler)
- Açık/sorun: CI x86 makinesi rastgele (Xeon 6975P'de tek koşu 0,80×, tekrarlı ölçülmedi); yerel konteyner tek koşuda %40'a varan oynama

### faz-9/03-c-odunc-api — tamam (f1f66d3, a4ca004, a04c17e)
- Ne var: serveslot_plugin.h `ssp_send_begin/commit/abort`, `ssp_recv_begin/end` (`ssp__next`, `ssp__intact`, `ssp__advance`, `ssp__await`); ssp_topic `lent`/`lent_len`/`lent_at`; counter.c `lend-pub`/`lend`; sdks.rs `c_borrow_api_writes_and_reads_in_place`, saldırı kurbanı `c-lend`; zc.c `inplace`, bench `c-inplace` (-O3, `SERVESLOT_ZC_CFLAGS`)
- Sonraki adımın kullanacağı: aynı halka adımları Python'da (`begin`→ yuva, `end`→ damga kontrolü); bench oranları `c_inplace_vs_*`
- Çalıştır: `cargo test -p serveslot-core --test sdks c_borrow` · `python3 scripts/zero_copy_bench.py --paths c-copy,c-inplace --repeat 3`
- Ölçüm (CI, 3 tekrar): C ödünç/kopya EPYC 9V45 1,60× / CPU 0,54 (1 MB), 1,71× / 0,47 (4 MB); arm64 1,77× / 0,53, 1,69× / 0,51; Xeon 6975P 0,83× (1 MB, D-104) 2,57× (4 MB) (results/2026-12-12-*-c-odunc*.json); saldırı 10/10 beklenen (results/2026-12-12-x86-saldiri-c-odunc.jsonl)
- Karar: D-105
- Açık/sorun: Windows CI testleri yeşil (f1f66d3); C/soket 1 MB EPYC 2,81× (<3×, 06'da); Intel'de C v3 ölçülmedi

### faz-9/04-python-odunc-api — tamam (428a3da, 6c9ff63)
- Ne var: serveslot_plugin.py `Topic.loan(n)` → `_Loan` (yazılabilir memoryview, temiz çıkışta yayın), `Topic.borrow(timeout)` → `_Borrow` (salt okunur memoryview, çıkışta `release` + ilerleme), `Topic.intact()`; ortak `_begin`/`_commit`/`_next`/`_advance`/`_await`/`_view` (Windows: `PyMemoryView_FromMemory`); counter.py `lend-pub`/`lend`; sdks.rs `borrow_apis_write_and_read_in_place` (C+Python), saldırı kurbanı `py-lend`; bench `python-inplace`
- Sonraki adımın kullanacağı: halka adımları (begin/commit, next/intact/advance) her SDK'da aynı; bench `--paths`
- Çalıştır: `cargo test -p serveslot-core --test sdks borrow_apis`
- Ölçüm (CI, 3 tekrar): Python ödünç/kopya CPU EPYC 7763 0,34 (1 MB) 0,20 (4 MB), arm64 0,33 / 0,29; kayıt/sn 367 bin / 300 bin (x86), 123 bin (arm64); MB/sn oranı (6,7–93×) adlık: Python yolu baytlara dokunmaz (results/2026-12-13-{x86-epyc7763,arm64}-py-odunc.json); saldırı 10/10 beklenen (results/2026-12-13-x86-saldiri-py-odunc.jsonl)
- Karar: D-106
- Açık/sorun: macOS ve Windows testleri yeşil (428a3da); Python ödünç/soket MB/sn kıyası adil değil (06'da baytlara dokunan yük gerekir)
