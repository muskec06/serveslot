# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-9/02b Intel'de 1 MB yerinde okuma.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-12 faz-8 faz sonu](reports/2026-12-12-faz-8-faz-sonu.md)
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
| [02b-intel-1mb-yerinde](steps/faz-9/02b-intel-1mb-yerinde.md) | bekliyor | |
| [03-c-odunc-api](steps/faz-9/03-c-odunc-api.md) | bekliyor | |
| [04-python-odunc-api](steps/faz-9/04-python-odunc-api.md) | bekliyor | |
| [05-gomulu-host-odunc](steps/faz-9/05-gomulu-host-odunc.md) | bekliyor | |
| [06-zincir-ve-kiyas](steps/faz-9/06-zincir-ve-kiyas.md) | bekliyor | |
| [07-faz9-kapisi](steps/faz-9/07-faz9-kapisi.md) | bekliyor | |

## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-9/02-rust-odunc-api — tamam (c706f40, f53d7a9)
- Ne var: ring.rs `Publisher::loan` → `Loan` (`DerefMut`, `seq`, `commit`), `Subscriber::borrow`/`borrow_timeout` → `Borrowed` (`Deref`, `intact`, düşünce ilerler); map.rs `bytes`/`bytes_mut`; `send_with` ve lossless `recv_with` bunların üstünde; testee `zc` `loan` kipi, bench `rust-loan`
- Sonraki adımın kullanacağı: `p.loan(len)?` + `commit()`, `s.borrow_timeout(t)`; bench oranları `loan_vs_{copy,inplace,socket}_*`
- Çalıştır: `cargo test -p serveslot-sdk --lib ring` · `python3 scripts/zero_copy_bench.py`
- Ölçüm (CI): loan/inplace 0,98–1,14×; loan/copy arm64 1,61× (1 MB), 1,82× (4 MB); Xeon 6975P-C 2,66× (4 MB) ama 0,80× (1 MB, inplace de 0,76×) (results/2026-12-12-{x86-xeon6975p,arm64}-odunc-api.json)
- Karar: D-103
- Açık/sorun: Intel 1 MB hedefi tutmadı (yerinde yolun kendisi; API değil) → 02b; CI x86 makinesi değişken (01 EPYC, 02 Xeon)

### faz-9/01-olcum-tabani — tamam (76ca313, 156eff7)
- Ne var: scripts/zero_copy_bench.py → crates/serveslot-core/tests/zero_copy.rs (`#[ignore]`, Linux); testee `zc` (pub/sub copy|inplace, sockpub/socksub); tests/bench/zc.c, zc.py; linux.yml `zero-copy` işi (x86, arm64)
- Sonraki adımın kullanacağı: zero_copy.rs `cases` dizisine yeni yol (`rust-loan`, `c-inplace`, `python-inplace`) eklenir; `result()` JSON biçimi
- Çalıştır: `python3 scripts/zero_copy_bench.py --out results/<tarih>-<mimari>-kopyasiz-taban.json`
- Ölçüm: EPYC 7763 / arm64 CI: Rust yerinde/kopyalı 2,05–2,31× / 1,59–1,76× verim, CPU 0,32–0,49× / 0,45–0,64×; yerinde/soket 3,76–7,54× / 3,53–4,40× (results/2026-12-12-{x86-epyc7763,arm64}-kopyasiz-taban.json)
- Karar: D-102 (hedefler 02–06'da)
- Açık/sorun: tek koşu; CPU süreç ömrü boyunca 10 ms tıkla (başlangıç ve 1,5 sn bekleme dahil); 76ca313'te arm64 10 dk soak'ta iki kayıplı abone 31 ve 21 kayıt kaybetti (ilk kez), yeniden koşu yeşil → izlenecek

### faz-8/07-faz8-kapisi — tamam (77f04e4, e67023e)
- Ne var: scripts/gate_faz8.py (6 ölçüt, Faz 7 kapısını çağırır), scripts/collect_evidence.py (commit'in CI artefaktları → gate adları, ci-runs.json); CI saldırı çıktısı `saldiri-*.json` (Linux x86/arm64 hostile işi, macOS, Windows)
- Sonraki adımın kullanacağı: `python3 scripts/collect_evidence.py --sha <commit> --dir <klasör>` → `gate_faz8.py --evidence <klasör>`
- Çalıştır: `python3 scripts/gate_faz8.py --evidence <klasör> --out results/<tarih>-gate-faz8.json`
- Ölçüm: 6/6; 4 platformda 10/10 saldırı; 29/29 bulgu; 2 sa soak RSS 5100→5128 KB x86 (results/2026-12-12-gate-faz8.json, -kapi8-*.json)
- Karar: D-100
- Açık/sorun: Windows `registered_word_wakes_through_its_event` yarışı (testte) düzeltildi; Faz 9 = kopyasız SDK API'si (D-101), adımlar docs/steps/faz-9/
