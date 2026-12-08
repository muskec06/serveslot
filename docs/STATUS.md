# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-5/05 Güvenlik gözden geçirmesi.
**Rapor sayacı:** 0/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-08 faz-5 ara](reports/2026-12-08-faz-5-ara.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013), Faz 1 (kapı geçti 2026-12-05, D-028), Faz 2 (kapı geçti 2026-12-06, D-032), Faz 3 (kapı geçti 2026-12-07, D-049), Faz 4 Linux (kapı geçti 2026-12-07, D-056)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 14 | tamam |
| 2 | macOS | 12 | tamam |
| 3 | Windows | 16 | tamam |
| 4 | Yayın hazırlığı (Linux; macOS/Windows paketleri ertelendi) | 10 | tamam |
| 5 | Linux üretim sağlamlığı | 6 | aktif |

## Faz 5

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-yukseltme-yolu](steps/faz-5/01-yukseltme-yolu.md) | tamam | (0e0cf81) |
| [02-dayaniklilik](steps/faz-5/02-dayaniklilik.md) | tamam | (cfbc870) |
| [03-gozlemlenebilirlik](steps/faz-5/03-gozlemlenebilirlik.md) | tamam | (8447674) |
| [04-fuzz](steps/faz-5/04-fuzz.md) | tamam | (c610574) |
| [05-guvenlik-gozden-gecirme](steps/faz-5/05-guvenlik-gozden-gecirme.md) | bekliyor | |
| [06-faz5-kapisi](steps/faz-5/06-faz5-kapisi.md) | bekliyor | |
## Kullanıcıdan beklenen
- Kararlar devredildi (2026-12-04). Repo public, lisans çift: AGPL-3.0-only + ticari (D-047); ticari sözleşme metni, CLA ve marka tescili kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)
- Seatbelt'te kök dizin (`/`) okunamazsa her program dyld'de SIGABRT ile, çıktısız ölür; /private/var/db ve /private/preboot eklemek çözmez, `(literal "/")` çözer (CI ikiye bölme, results/2026-12-05-arm64-macos-sandbox.json)
- Windows bekleme yoklamasını 4000'e çıkarmak 1000'den iyi değil; 2 ms dilimi kısaltmak gereksiz: zaman aşımı ~0 (results/2026-12-07-x86-win-64k-spin.json)

## Devir notları (son 3)

### faz-5/04-fuzz — tamam (c610574)
- Ne var: crates/serveslot-core/src/fuzz.rs (manifest, package, signature, message giriş noktaları; seeds, Rng, mutate; kararlı rastgele girdi testi); fuzz/ (cargo-fuzz, çalışma alanı dışında); scripts/fuzz.sh; .github/workflows/fuzz.yml (elle, `minutes`); `package::inspect_reader`, `sign::parse_public`, `Signer::from_seed`
- Sonraki adımın kullanacağı: fuzz.rs giriş noktaları kötü niyetli girdi takımı için
- Çalıştır: `bash scripts/fuzz.sh 1800` (nightly + cargo-fuzz); kısa sürüm her `cargo test`'te
- Ölçüm: hedef başına 30 dk bulgusuz: manifest 16,9 M, package 18,3 M, signature 4,2 M, message 452,7 M deneme (CI x86_64 koşucular, run 48015090829; results/2026-12-08-x86-fuzz.json)
- Bulgu: paket okuyucu kısa girdide üyenin bildirdiği boyutu (≤ 64 MiB) önden ayırıyordu → düzeltildi, gerileme testi
- Karar: D-061

### faz-5/03-gozlemlenebilirlik — tamam (8447674)
- Ne var: crates/serveslotd/src/status.rs (Observer, Snapshot::to_json/to_text/to_prometheus, ControlSocket, query); `serveslotd status [--json]`, `run --metrics-file`; lib `run_observed` + `Observe`; SDK `Subscriber::published/cursors`; `Bus::topics`, `Supervisor::running_since`; SERVER.md "Status and metrics"
- Sonraki adımın kullanacağı: denetim soketi isteği tek satır (`json`/`text`, en çok 64 bayt) — fuzz hedefi adayı
- Çalıştır: `cargo test -p serveslotd --test status`; `python3 scripts/observe_overhead.py --seconds 180`
- Ölçüm: ek yük +0,02 puan CPU (0,150 → 0,171 %; metrik dosyası + saniyede 1 sorgu), sorgu medyanı 3,5 ms (Xeon @2.30GHz 4 çekirdek VM; results/2026-12-08-x86-gozlem-yuku.json)
- Karar: D-060
- Açık: kayıplı abonelerin atladığı kayıtları çalışma zamanı görmez (abone kendisi sayar); Windows'ta status yok

### faz-5/02-dayaniklilik — tamam (cfbc870)
- Ne var: scripts/soak.py (10 src→sink çifti 4 KiB×1000/s, 5 ticker, 2 çökücü; 15 s'de bir SIGKILL, 60 s'de bir imzalı paket kur/kaldır; 10 ölçüt); serveslot-stage sink `--repeat`; linux.yml `soak` işi (`soak_minutes`, varsayılan 10)
- Sonraki adımın kullanacağı: soak.py örnekleyicisi (rss/fds/threads/shm/state) metrik alanları için referans
- Çalıştır: `sudo python3 scripts/soak.py --duration 7200`
- Ölçüm: 120 dk 10/10 iki mimaride; RSS 4298→4340 KB (x86, EPYC 7763), 3792→3824 KB (arm64); fds 95, thread 36 sabit; 479 öldürme, 80 kurulum, 39 kaldırma, kayıp 0 (run 47980925340; results/2026-12-08-{x86,arm64}-dayaniklilik.json)
- Karar: D-059 (dayanıklılık ölçütleri)
- Açık: soak kaynakları öldürmez (sıra 0'dan başlar, kayıp gibi görünür)

