# 01c — Kayıpsız masaüstü zinciri kıyası

**Amaç:** Masaüstü zinciri lossless konularla aşırı yükte işi boşa harcamaz; ölçülür.

**Önkoşul:** 01b.

**Oku:** examples/desktop/chain.py, scripts/desktop_bench.py, results/2026-12-08-x86-masaustu-kiyas.json.

**Yapılacaklar**
- chain.py: `write_slots(..., lossless=True)` ve `Serveslot(..., lossless=[...])` (`serveslot_start_lossless`); sürücü gönderimi zaman aşımıyla kaynağında düşürür.
- desktop_bench.py'ye üçüncü yol: paylaşımlı bellek + lossless; aynı 5 yapılandırma, iki mimaride CI.
- Hedef: 1000 istekte lossless verim ≥ soket verimi × 0,95 ve zincir içinde kayıp 0; 30–60 kare/sn'de gecikme lossy'den kötü değil. Tutmazsa nedeni ölçülür ve yazılır.

**Bitti sayılır:** results/'ta üç yollu kıyas; README "Desktop demo" ölçülen sayılarla güncel; karar DECISIONS'ta.

**Kapsam dışı:** Yeni demo uygulaması; GPU.
