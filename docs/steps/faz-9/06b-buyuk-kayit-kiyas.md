# 06b — Büyük kayıtta rakip kıyası

**Amaç:** Kopyasız üstünlük büyük kayıtta rakiplere karşı aynı düzenekte yeniden ölçülür; README ve PROJECT yalnız ölçülen sayılarla güncellenir (06'nın ikinci yarısı).

**Önkoşul:** 06a.

**Oku:** crates/serveslot-bench (kıyas yolları), scripts/zero_copy_bench.py, results/*-kopyasiz-zincir.json.

**Yapılacaklar**
- Büyük kayıt kıyası (64 KB–4 MB) Unix soket, gRPC/go-plugin, Extism, Docker ile aynı makine ve yükte tekrarlanır; Serveslot tarafı ödünç yolu.
- README ve PROJECT yalnız ölçülen sayılarla güncellenir.

**Bitti sayılır:** results/<tarih>-*-kiyas.json; ≥1 MB kayıtta her SDK'nın kopyasız yolu Unix soketin ≥3 katı verimde (01: Rust kopyasız 3,8–7,5×; Python için bayta dokunan yük, D-106) ya da gerekçeli açık.

**Kapsam dışı:** Yeni rakip.
