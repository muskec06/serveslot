# Durum

Her oturum aşağıdaki tabloda ilk "bekliyor" veya "yarım" adımı uygular.
Kurallar: CLAUDE.md → "Oturum düzeni". Faz bitince sonraki fazın tablosu buraya
docs/steps/<faz>/ dosya adlarından kurulur.

**Sıradaki adım:** faz-1/03 kopyasız okuma + kayıpsız kip (E-2: Edgeslot protokol değişikliği, dalda; D-021). Sonra 04, 06b, 07b, 10b.
**Rapor sayacı:** 2/4 tamamlanan adım (4'te ara rapor; faz sonunda faz raporu)
**Son rapor:** [2026-12-04 faz-0 faz sonu](reports/2026-12-04-faz-0-faz-sonu.md)
**Tamamlanan fazlar:** Faz 0 (kapı geçti 2026-12-04, D-013)

## Fazlar

| Faz | Ad | Adım | Durum |
| --- | --- | --- | --- |
| 0 | Kanıt (Linux x86_64) | 9 | tamam |
| 1 | Linux sunucu ve masaüstü ürünü | 10 | aktif |
| 2 | macOS | — | bekliyor |
| 3 | Windows | — | bekliyor |

## Faz 1

| Adım | Durum | Commit |
| --- | --- | --- |
| [01-yeni-ad](steps/faz-1/01-yeni-ad.md) | tamam | 283d92d |
| [02-edgeslot-buyuk-kayit](steps/faz-1/02-edgeslot-buyuk-kayit.md) | tamam | 8a525e5 (Edgeslot 264a990, dal) |
| [03-edgeslot-kopyasiz-okuma](steps/faz-1/03-edgeslot-kopyasiz-okuma.md) | ertelendi | D-015 |
| [04-edgeslot-gunluk-kancasi](steps/faz-1/04-edgeslot-gunluk-kancasi.md) | ertelendi | D-015 |
| [05-sdk-c-python](steps/faz-1/05-sdk-c-python.md) | tamam | e327e30 |
| [06a-paket-geri-alma](steps/faz-1/06a-paket-geri-alma.md) | tamam | da24144 |
| [06b-kendini-guncelleme](steps/faz-1/06b-kendini-guncelleme.md) | ertelendi | E-5, D-015 |
| [07a-medya-hatti-olcum](steps/faz-1/07a-medya-hatti-olcum.md) | tamam | d3f1e38 |
| [07c-dagitim-olcum](steps/faz-1/07c-dagitim-olcum.md) | tamam | 642d5ae |
| [07b-medya-hatti-serveslotd](steps/faz-1/07b-medya-hatti-serveslotd.md) | ertelendi | E-1, E-2 |
| [08-cgroup-v2-olcum](steps/faz-1/08-cgroup-v2-olcum.md) | tamam | 7742db2 |
| [09-belgeler](steps/faz-1/09-belgeler.md) | tamam | 7061632 |
| [10a-faz1-ara-kapi](steps/faz-1/10a-faz1-ara-kapi.md) | tamam | 802e5da |
| [10b-faz1-kapisi](steps/faz-1/10b-faz1-kapisi.md) | bekliyor | 02–04, 06b, 07b sonrası |

Durum değerleri: bekliyor · yarım · tamam · atlandı · ertelendi

## Kullanıcıdan beklenen
- Edgeslot çekirdek istekleri E-1..E-5 (docs/plans/edgeslot-istekleri.md): Edgeslot'ta başka oturum etkin; ya o oturuma sıraya alınmalı ya da bu oturuma çekirdekte çalışma izni verilmeli. Kalan tüm Faz 1 adımları buna bağlı.
- Faz 2 (macOS) için deneme makinesi: Mac (Remote Control) ya da ücretli CI (docs/plans/faz-2-taslak.md).
- Kararlar devredildi (2026-12-04). Lisans/yayın sonra (D-001); marka tescili araştırması kullanıcıda.

## Denenip alınmayanlar (en fazla 5 satır; eskiler history'ye)

## Devir notları (son 3)

### faz-1/10a-faz1-ara-kapi — tamam (802e5da)
- Ne var: scripts/gate_faz1.py (8 ölçüt; çekirdeğe bağlı olanlar "pending"); docs/steps/faz-1/10b; docs/plans/faz-2-taslak.md; rapor docs/reports/2026-12-05-faz-1-ara-kapi.md
- Çalıştır: `sudo python3 scripts/gate_faz1.py` (~25 dk)
- Ölçüm (results/2026-12-05-x86-gate-faz1.json, Xeon 4 vCPU VM): 6 PASS, 2 PENDING (E-1, E-2); medya hattı halka 14.5 / soket 16.0 / gRPC 23.4–27.3 CPU ms/çerçeve
- Karar: D-019 (kapı 10a/10b; Faz 2 başlamaz).
- Açık: halka–soket farkı dar (~%10); ölçüt kırılgan olabilir.

### faz-1/07c-dagitim-olcum — tamam (642d5ae)
- Ne var: crates/serveslot-bench/src/fanout.rs (`fanout`, `fanout-run`, `fanout-cons`; K tüketiciye kredi, hazır sayacı); pipeline başlangıç yarışı düzeltildi; çocuk süreçler ebeveynle ölür (PDEATHSIG)
- Çalıştır: `target/release/serveslot-bench fanout --out results/<tarih>-x86-dagitim.json` (~3 dk)
- Ölçüm (results/2026-12-05-x86-dagitim.json, Xeon 4 vCPU VM, 1 MB): K=4 teslim halka 21 990, yerinde 33 872, soket 3 899, gRPC 3 136 MB/s; CPU s/GB 0.134 / 0.098 / 0.383 / 1.060
- Karar: ürün anlatısı dağıtım (çok tüketici) üzerine kurulur; README'de ilk tablo.
- Açık: K=4'te 5 süreç 4 vCPU'yu paylaşıyor.

### faz-1/02-edgeslot-buyuk-kayit — tamam (8a525e5)
- Ne var: Edgeslot dalı serveslot/e1-e2a 264a990 (MAX_RECORD_SIZE 64 MiB, yayıncıda `capacity`, halka ≤1 GiB; check OK); Serveslot rev o commit; tests/large.rs (4 MiB serveslotd altında); scripts/large_records.py
- Çalıştır: `python3 scripts/large_records.py --out results/<tarih>-x86-buyuk-kayit.json` (~1.5 dk)
- Ölçüm (results/2026-12-05-x86-buyuk-kayit.json, Xeon 4 vCPU VM): serveslotd halkası soketten ~%20 az CPU (1 MiB 400/s: 38.8 vs 48.6 %), p99 0.46 vs 0.98 ms; 4 MiB 400/s'de tüketici yetişemiyor → halka 703 kayıt kaybetti, soket kaybetmedi
- Karar: D-021 (Edgeslot dalı; main'e birleştirme Edgeslot tarafında). E-2 kayıpsız kip ürün için şart.
- Açık: dal Edgeslot main'e birleşmedi.

