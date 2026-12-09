# 01 — Geri basınçlı masaüstü zinciri

**Amaç:** Aşırı yükte kayıplı halka önceki aşamanın işini boşa harcatıyor (D-070: 1000 istekte soket 405/sn, paylaşımlı bellek 318–331/sn). Masaüstü zinciri lossless konularla çalışır; aşırı yükte iş boşa gitmez.

**Önkoşul:** Faz 6 kapısı.

**Oku:** examples/desktop/chain.py, scripts/desktop_bench.py, crates/serveslot/src/lib.rs (`TopicInfo.cursor`, `publisher`, `subscriber`), crates/serveslot-core/src/bus.rs (`release_cursor`), results/2026-12-08-x86-masaustu-kiyas.json.

**Yapılacaklar**
- Gömülü uygulama lossless bir konuya abone olabilir (kendi imleci; gerekiyorsa manifest/C ABI'ye eklenir, testi vardır); uygulama yayıncısı lossless konuda doluysa bekler/zaman aşımı döner.
- desktop_bench.py'ye üçüncü yol: paylaşımlı bellek + lossless; aynı 5 yapılandırma, iki mimaride CI.
- Hedef: 1000 istekte lossless verim ≥ soket verimi × 0,95 ve kayıp 0; 30–60 kare/sn'de gecikme lossy'den kötü değil. Tutmazsa nedeni ölçülür ve yazılır.

**Bitti sayılır:** results/'ta üç yollu kıyas; README "Desktop demo" ölçülen sayılarla güncel; karar DECISIONS'ta.

**Kapsam dışı:** Yeni demo uygulaması; GPU.
