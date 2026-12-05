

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
