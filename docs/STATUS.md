# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-9/02 Rust SDK ödünç API'si.
**Rapor sayacı:** 1/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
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
| 9 | Kopyasız SDK API'si | 7 | aktif |

## Faz 9

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-olcum-tabani](steps/faz-9/01-olcum-tabani.md) | tamam | (76ca313, 156eff7) |
| [02-rust-odunc-api](steps/faz-9/02-rust-odunc-api.md) | bekliyor | |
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

### faz-8/06f-anahtar-kapsami-guncelleme-acl — tamam (37c0337)
- Ne var: sign.rs `Scoped`, `parse_trusted`, `Trust::Scoped`, `keygen_allowing`, `verify(.., name)`; selfupdate.rs `good` dosyası (`read_good`/`write_good`); windows/sandbox.rs `GRANTS_FILE`, `wanted`, `stale`, `revoke_if_allowed`; serveslotd `keygen --allow`
- Sonraki adımın kullanacağı: `sign::verify(sums, sig, trust, name)`, `sign::RUNTIME`
- Çalıştır: `cargo test -p serveslot-core --lib trusted_keys_are_scoped` · `cargo test -p serveslot-core --lib a_version_installed`
- Ölçüm: yok (doğruluk testleri; x86 Xeon konteyner, results/2026-12-12-x86-anahtar-kapsami.json)
- Karar: D-099 (anahtar kapsamı; kapsamsız anahtar çalışma zamanını imzalayamaz)
- Açık/sorun: X6 Windows testleri yalnız CI'da çalışır (yerelde `cargo check --target x86_64-pc-windows-msvc`); inceleme 29/29 kapalı veya belgeli
