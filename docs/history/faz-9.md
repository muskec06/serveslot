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
