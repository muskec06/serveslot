

### faz-1/09-belgeler — tamam (7061632)
- Ne var: docs/PLUGINS.md, docs/EMBEDDING.md, docs/BENCHMARKS.md (tüm sayılar kaynak dosyalı + "Not measured"); examples/embedding/app.c; scripts/doc_check.py (`<!-- doc-check expect=.. -->` blokları temiz klonda)
- Sonraki adımın kullanacağı: `python3 scripts/doc_check.py` (kapıda bir ölçüt olabilir)
- Çalıştır: `python3 scripts/doc_check.py` (3/3)
- Karar: belgeler İngilizce; manifest başvurusu Edgeslot docs/MANIFEST.md'ye yönlendirilir (kopya yok).
- Açık: sdk_path.sh artık sembolik bağdan çağrılabiliyor (readlink -f).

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
