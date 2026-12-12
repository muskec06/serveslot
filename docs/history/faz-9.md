# Faz 9 eski devir notları

### faz-9/01-olcum-tabani — tamam (76ca313, 156eff7)
- Ne var: scripts/zero_copy_bench.py → crates/serveslot-core/tests/zero_copy.rs (`#[ignore]`, Linux); testee `zc` (pub/sub copy|inplace, sockpub/socksub); tests/bench/zc.c, zc.py; linux.yml `zero-copy` işi (x86, arm64)
- Sonraki adımın kullanacağı: zero_copy.rs `cases` dizisine yeni yol (`rust-loan`, `c-inplace`, `python-inplace`) eklenir; `result()` JSON biçimi
- Çalıştır: `python3 scripts/zero_copy_bench.py --out results/<tarih>-<mimari>-kopyasiz-taban.json`
- Ölçüm: EPYC 7763 / arm64 CI: Rust yerinde/kopyalı 2,05–2,31× / 1,59–1,76× verim, CPU 0,32–0,49× / 0,45–0,64×; yerinde/soket 3,76–7,54× / 3,53–4,40× (results/2026-12-12-{x86-epyc7763,arm64}-kopyasiz-taban.json)
- Karar: D-102 (hedefler 02–06'da)
- Açık/sorun: tek koşu; CPU süreç ömrü boyunca 10 ms tıkla (başlangıç ve 1,5 sn bekleme dahil); 76ca313'te arm64 10 dk soak'ta iki kayıplı abone 31 ve 21 kayıt kaybetti (ilk kez), yeniden koşu yeşil → izlenecek
