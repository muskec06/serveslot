

### faz-1/09-belgeler — tamam (7061632)
- Ne var: docs/PLUGINS.md, docs/EMBEDDING.md, docs/BENCHMARKS.md (tüm sayılar kaynak dosyalı + "Not measured"); examples/embedding/app.c; scripts/doc_check.py (`<!-- doc-check expect=.. -->` blokları temiz klonda)
- Sonraki adımın kullanacağı: `python3 scripts/doc_check.py` (kapıda bir ölçüt olabilir)
- Çalıştır: `python3 scripts/doc_check.py` (3/3)
- Karar: belgeler İngilizce; manifest başvurusu Edgeslot docs/MANIFEST.md'ye yönlendirilir (kopya yok).
- Açık: sdk_path.sh artık sembolik bağdan çağrılabiliyor (readlink -f).
